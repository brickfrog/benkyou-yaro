"""Validate the submitted artifact independently of key order and spacing."""
import json
from pathlib import Path


def distinct(pairs):
    fields = dict(pairs)
    if len(fields) != len(pairs):
        raise ValueError("A key appears more than once.")
    return fields


def check():
    data = json.loads(Path("work/policy.json").read_text(encoding="utf-8"), object_pairs_hook=distinct)
    expected = {"loan_days": 21, "renewal_limit": 2, "email_enabled": True, "reminder_days": [7, 1]}
    if not isinstance(data, dict) or data.keys() != expected.keys():
        return 0, "Use one object with exactly the four required keys."
    for key, value in expected.items():
        if json.dumps(data[key]) != json.dumps(value):
            return 0, f"Check the value and JSON type of {key}."
    return 1, "The policy is ready to load."


try:
    score, detail = check()
except (OSError, ValueError, RecursionError) as exc:
    score, detail = 0, str(exc)[:420]
Path("out/reward.json").write_text(json.dumps({"correctness": score, "detail": detail}), encoding="utf-8")
