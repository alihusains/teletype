// Settings, Experimental tab (spec B2): features that work but are still
// settling. Command Mode here is the same `commandModeEnabled` field the
// Command Mode screen's switch writes (owner decision Q5), so the two always
// agree. No Advanced area.

import { navigateTo } from "../../lib/useTauriEvent";
import { Explainer, LinkButton, Row, Section, Select, Toggle } from "../primitives";
import { TabLead, type TabProps } from "./shared";

export function ExperimentalTab({ settings, write }: TabProps) {
  return (
    <>
      <TabLead>Early features. They work, but they may change or move.</TabLead>

      <Section title="Experiments">
        <Row
          label="Command Mode"
          hint={
            <>
              Say what to do instead of what to type, like “open Safari”. Shortcut and model are on the{" "}
              <LinkButton onClick={() => navigateTo("command-mode")}>Command Mode</LinkButton> screen.
            </>
          }
          first
        >
          <Toggle
            label="Command Mode"
            checked={!!settings.commandModeEnabled}
            onChange={(v) => write({ commandModeEnabled: v })}
          />
        </Row>
        <Row label="Start recording early">
          <Explainer text="Teletype starts listening a moment before you press the shortcut, so your first word is never cut off. While Teletype is open listens only when its window is in front; Always listens in the background too. Nothing is kept unless you dictate." />
          <Select
            label="Start recording early"
            value={settings.instantStart || "off"}
            onChange={(v) => write({ instantStart: v })}
            options={[
              { value: "off", label: "Off" },
              { value: "while_app_active", label: "While Teletype is open" },
              { value: "always", label: "Always" },
            ]}
          />
        </Row>
        <Row label="Developer tab" hint="Adds a tab with the live log and engine diagnostics.">
          <Toggle
            label="Developer tab"
            checked={settings.enableDeveloperTab}
            onChange={(v) => write({ enableDeveloperTab: v })}
          />
        </Row>
      </Section>
    </>
  );
}
