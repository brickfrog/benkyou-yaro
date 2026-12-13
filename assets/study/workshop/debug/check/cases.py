"""Reproduce both reported faults and guard the cases that already worked."""
import json
from pathlib import Path

cases = [
    ((20, 20, 0), 34),
    ((20, 12, 0), 34),
    ((3, 1, 0), 17),
    ((365, 365, 0), 379),
    ((8, 9, 0), None),
    ((1, 1, 1), None),
    ((76, 75, 2), None),
    ((10, 30, 2), None),
]
passed = 0
detail = ""
try:
    from work.renew import renew

    for args, expected in cases:
        got = renew(*args)
        if type(got) is type(expected) and got == expected:
            passed += 1
        elif not detail:
            detail = f"renew{args} returned {got!r}. Expected {expected!r}."[:360]
except Exception as error:
    detail = f"{type(error).__name__} {error}"[:360]

result = {
    "correctness": passed / len(cases),
    "detail": f"{passed} of {len(cases)} renewals matched. " + (detail or "Both fixes and guard cases passed."),
}
Path("out/reward.json").write_text(json.dumps(result), encoding="utf-8")
