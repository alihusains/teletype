// claim: ui-behavior
/**
 * The Polish prompt constants in ui/src/screens/polish/types.ts are verbatim
 * copies of the Rust defaults in crates/teletype-core/src/transforms/mod.rs.
 * This reads the Rust file as text and fails the moment the two drift, so the
 * prompt the UI shows (and writes after a user edit) is the one Rust ships.
 */
import { describe, expect, it } from "vitest";

import {
  builtinPolishInstruction,
  composeInstruction,
  polishInstructionAfterRuleChange,
  polishInstructionFor,
} from "../screens/polish/promptCompose";
import {
  CORE_RULES,
  DEFAULT_RULES,
  POLISH_LEAD_LINE,
  POLISH_NEVER_INVENT_LINE,
  POLISH_RULES,
  POLISH_VERB_TENSE_LINE,
} from "../screens/polish/types";
import type { Transform } from "../screens/polish/types";

// The UI tsconfig has no Node types and the path sits outside Vite's allowed
// roots, so the file is read through a hand-typed dynamic import of node:fs.
async function readTransformsRs(): Promise<string> {
  const fs = (await import(/* @vite-ignore */ "node:" + "fs")) as {
    readFileSync: (p: string, enc: "utf8") => string;
  };
  const cwd = (globalThis as unknown as { process: { cwd: () => string } }).process.cwd();
  return fs.readFileSync(`${cwd}/../crates/teletype-core/src/transforms/mod.rs`, "utf8");
}

function rawConst(src: string, name: string): string {
  const m = src.match(new RegExp(`pub const ${name}: &str = r#"([\\s\\S]*?)"#;`));
  if (!m) throw new Error(`${name} not found in transforms/mod.rs`);
  return m[1];
}

function fragments(src: string): [string, string][] {
  const block = src.match(/pub const POLISH_RULE_FRAGMENTS[^=]*=\s*\[([\s\S]*?)\];/);
  if (!block) throw new Error("POLISH_RULE_FRAGMENTS not found in transforms/mod.rs");
  return [...block[1].matchAll(/\(\s*"([a-z]+)",\s*"((?:[^"\\]|\\.)*)",?\s*\)/g)].map((m) => [m[1], m[2]]);
}

const POLISH: Transform = {
  id: "builtin-polish",
  name: "Polish",
  description: "",
  instruction: "",
  shortcut: "",
  enabled: true,
  builtIn: true,
  autoApply: true,
};

describe("Polish prompt constants match the Rust defaults", () => {
  it("CORE_RULES is a verbatim copy", async () => {
    expect(CORE_RULES).toBe(rawConst(await readTransformsRs(), "CORE_RULES"));
  });

  it("the five rule fragments match POLISH_RULE_FRAGMENTS, in order", async () => {
    const rust = fragments(await readTransformsRs());
    expect(rust).toHaveLength(5);
    expect(POLISH_RULES.map((r) => [r.id, r.fragment])).toEqual(rust);
  });

  it("the default Polish body is byte-for-byte POLISH_INSTRUCTION, including both new lines", async () => {
    const rust = rawConst(await readTransformsRs(), "POLISH_INSTRUCTION");
    expect(rust).toContain(POLISH_LEAD_LINE);
    expect(rust).toContain(`- ${POLISH_VERB_TENSE_LINE}`);
    expect(rust).toContain(POLISH_NEVER_INVENT_LINE);
    expect(polishInstructionFor(DEFAULT_RULES)).toBe(rust);
  });

  it("the full default equals the stored built-in instruction format!(\"{CORE_RULES}\\n{POLISH_INSTRUCTION}\")", async () => {
    const src = await readTransformsRs();
    expect(src).toContain('instruction: format!("{CORE_RULES}\\n{POLISH_INSTRUCTION}")');
    const expected = `${rawConst(src, "CORE_RULES")}\n${rawConst(src, "POLISH_INSTRUCTION")}`;
    expect(builtinPolishInstruction(DEFAULT_RULES)).toBe(expected);
    expect(composeInstruction(POLISH, [], DEFAULT_RULES)).toBe(expected);
  });
});

describe("Polish prompt composition follows the saved rules", () => {
  it("drops a rule that is off and keeps the always-on lines", () => {
    const text = polishInstructionFor({ ...DEFAULT_RULES, concise: false });
    expect(text).not.toContain(POLISH_RULES[0].fragment);
    expect(text).toContain(POLISH_VERB_TENSE_LINE);
    expect(text).toContain(POLISH_NEVER_INVENT_LINE);
  });

  it("a rule change keeps the extra instructions already saved on the preset", () => {
    const withExtras = composeInstruction(POLISH, [{ id: "a", text: "Keep British spelling", enabled: true }]);
    const next = polishInstructionAfterRuleChange({ ...POLISH, instruction: withExtras }, { ...DEFAULT_RULES, tone: false });
    expect(next).toContain("Keep British spelling");
    expect(next).not.toContain(POLISH_RULES[4].fragment);
    expect(next.match(/Additional instructions from the user/g)).toHaveLength(1);
  });

  it("re-saving extras on another preset never stacks earlier blocks", () => {
    const custom: Transform = { ...POLISH, id: "custom-1", builtIn: false, autoApply: false, instruction: "Be brief." };
    const once = composeInstruction(custom, [{ id: "a", text: "One", enabled: true }]);
    const twice = composeInstruction({ ...custom, instruction: once }, [{ id: "a", text: "Two", enabled: true }]);
    expect(twice).toBe("Be brief.\n\nAdditional instructions from the user:\nTwo");
  });
});
