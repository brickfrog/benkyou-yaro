import sqlite3
from pathlib import Path

db = sqlite3.connect(":memory:")
db.executescript("""
CREATE TABLE branches(name TEXT PRIMARY KEY);
CREATE TABLE loans(id INTEGER PRIMARY KEY, branch TEXT, returned INTEGER);
INSERT INTO branches VALUES ('North'), ('West'), ('East');
INSERT INTO loans VALUES (1,'North',0), (2,'West',1), (3,'North',0);
""")
for row in db.execute(Path("answer.sql").read_text(encoding="utf-8")):
    print(*row, sep=" | ")
