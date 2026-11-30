#!/usr/bin/env python3
"""Validate the Flow-parity eval corpus in evals/flow-parity/.

Structure check only. It never calls a model and scores no output. Not wired
into CI. Exit 0 when the corpus is valid, 2 when it is not.
"""
import json
import sys
from pathlib import Path

CORPUS = Path(__file__).resolve().parents[2] / "evals" / "flow-parity"
EM_DASH = chr(0x2014)

# Target counts are the spec's "Corpus needed" column (section G).
TARGETS = {
    "g02_formal.jsonl": 30,
    "g03_casual.jsonl": 30,
    "g04_very_casual.jsonl": 30,
    "g05_excited.jsonl": 30,
    "g07_cleanup_off.jsonl": 50,
    "g08_cleanup_light.jsonl": 100,
    "g10_backtrack_positive.jsonl": 40,
    "g11_backtrack_negative.jsonl": 20,
    "g12_spoken_punctuation.jsonl": 18,
    "g13_spoken_lists.jsonl": 20,
}


def check_nonempty(value, path):
    """Yield problems for any empty string found in a nested value."""
    if isinstance(value, str):
        if not value.strip():
            yield f"empty string at {path}"
    elif isinstance(value, dict):
        for k, v in value.items():
            yield from check_nonempty(v, f"{path}.{k}")
    elif isinstance(value, list):
        for i, v in enumerate(value):
            yield from check_nonempty(v, f"{path}[{i}]")


def validate_file(path):
    errors, count, seen = [], 0, set()
    for lineno, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        if not line.strip():
            continue
        where = f"{path.name}:{lineno}"
        if EM_DASH in line:
            errors.append(f"{where}: contains an em dash")
        try:
            case = json.loads(line)
        except json.JSONDecodeError as exc:
            errors.append(f"{where}: invalid JSON ({exc})")
            continue
        count += 1
        if not isinstance(case, dict):
            errors.append(f"{where}: case is not a JSON object")
            continue
        for field in ("id", "input", "notes"):
            if not isinstance(case.get(field), str):
                errors.append(f"{where}: missing or non-string '{field}'")
        has_exp = "expected" in case
        has_props = "expected_properties" in case
        if not (has_exp or has_props):
            errors.append(f"{where}: needs 'expected' or 'expected_properties'")
        if has_exp and not isinstance(case["expected"], str):
            errors.append(f"{where}: 'expected' must be a string")
        if has_props and not (isinstance(case["expected_properties"], dict) and case["expected_properties"]):
            errors.append(f"{where}: 'expected_properties' must be a non-empty object")
        errors.extend(f"{where}: {p}" for p in check_nonempty(case, "case"))
        cid = case.get("id")
        if isinstance(cid, str):
            if cid in seen:
                errors.append(f"{where}: duplicate id '{cid}'")
            seen.add(cid)
    return count, errors


def main():
    files = sorted(CORPUS.glob("*.jsonl"))
    all_errors = []
    print("Flow-parity corpus check (structure only)")
    for name in TARGETS:
        if not (CORPUS / name).exists():
            all_errors.append(f"{name}: file is missing")
    for path in files:
        count, errors = validate_file(path)
        all_errors.extend(errors)
        target = TARGETS.get(path.name)
        if target is None:
            all_errors.append(f"{path.name}: not listed in TARGETS")
            print(f"  {path.name}: {count} cases, no target")
        else:
            print(f"  {path.name}: {count} / {target} (gap {max(target - count, 0)})")
    print("No model was called. No output has been scored. This is not a parity claim.")
    if all_errors:
        print(f"INVALID: {len(all_errors)} problem(s)", file=sys.stderr)
        for e in all_errors:
            print(f"  {e}", file=sys.stderr)
        return 2
    print("VALID")
    return 0


if __name__ == "__main__":
    sys.exit(main())
