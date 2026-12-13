Write one SQLite SELECT in answer.sql. The report needs one row per branch, including branches with no loans. Return the branch name followed by the number of loans still out. Sort by name ascending.

branches(name TEXT PRIMARY KEY)
loans(id INTEGER PRIMARY KEY, branch TEXT, returned INTEGER)

Each loan belongs to one branch. A returned value of 0 means the loan is still out, 1 means it is back. Count loans, including multiple open loans at the same branch.

Run shows a small example. East should have 0, North 2 and West 0. Submit tries other libraries too.
