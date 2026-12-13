"""Run the learner's pipeline against actual streams, including empty input."""
import json
import subprocess
from pathlib import Path

cases = [
    [("late", "The Left Hand of Darkness"), ("late", "Kindred"), ("late", "Kindred")],
    [("returned", "Dune"), ("current", "The late shift")],
    [("late", "North and South"), ("late", "north"), ("late", "A Book")],
    [("late", "X"), ("returned", "X"), ("late", "A"), ("late", "X")],
    [("current", "late"), ("late", "Reader's  digest"), ("late", "3.14"), ("late", "七月")],
    [],
]
passed = 0
detail = ""
for rows in cases:
    stream = "".join(f"{status}\t{title}\n" for status, title in rows)
    expected = sorted({title for status, title in rows if status == "late"})
    try:
        job = subprocess.run(
            ["sh", "report.sh"], cwd="work", input=stream, encoding="utf-8",
            capture_output=True, timeout=2,
        )
        if job.returncode == 0 and job.stdout.splitlines() == expected:
            passed += 1
        elif not detail:
            detail = (job.stderr or f"Input {stream!r}. Expected {expected!r}, got {job.stdout!r}.")[:420]
    except (subprocess.TimeoutExpired, UnicodeError) as exc:
        detail = str(exc)[:420]
        break
result = {
    "correctness": passed / len(cases),
    "detail": f"{passed} of {len(cases)} reports matched. " + (detail or "Your report handles repeats and empty input."),
}
Path("out/reward.json").write_text(json.dumps(result), encoding="utf-8")
