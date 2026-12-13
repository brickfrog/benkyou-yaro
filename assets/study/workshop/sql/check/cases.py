"""Compare the query to an independent count on several small libraries."""
import json
import sqlite3
from pathlib import Path

cases = [
    (["North", "West", "East"], [("North", 0), ("West", 1), ("North", 0)]),
    (["Annex"], []),
    (["B", "A"], [("A", 1), ("B", 1), ("B", 1)]),
    ([], []),
    (["South", "Arcade", "Harbor"], [("Harbor", 1), ("South", 0), ("South", 1)]),
    (["River", "New Town"], [("River", 0)] * 4 + [("New Town", 0)] * 2),
]


def run(query, names, loans):
    db = sqlite3.connect(":memory:")
    try:
        db.execute("CREATE TABLE branches(name TEXT PRIMARY KEY)")
        db.execute("CREATE TABLE loans(id INTEGER PRIMARY KEY, branch TEXT, returned INTEGER)")
        db.executemany("INSERT INTO branches VALUES (?)", [(n,) for n in names])
        db.executemany("INSERT INTO loans(branch,returned) VALUES (?,?)", loans)
        db.execute("PRAGMA query_only = ON")
        rows = db.execute(query).fetchmany(len(names) + 1)
        expected = [(name, loans.count((name, 0))) for name in sorted(names)]
        return rows == expected, expected, rows
    finally:
        db.close()


passed = 0
detail = ""
try:
    sql = Path("work/answer.sql").read_text(encoding="utf-8")
    for names, loans in cases:
        ok, expected, rows = run(sql, names, loans)
        passed += ok
        if not ok and not detail:
            detail = f"Branches {names}, loans {loans}. Expected {expected}, got {rows!r}."[:420]
except (sqlite3.Error, OSError, UnicodeError) as exc:
    detail = str(exc)[:420]

result = {
    "correctness": passed / len(cases),
    "detail": f"{passed} of {len(cases)} libraries matched. " + (detail or "Every branch is accounted for."),
}
Path("out/reward.json").write_text(json.dumps(result), encoding="utf-8")
