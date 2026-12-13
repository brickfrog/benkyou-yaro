-- Include branches with no current loans.
SELECT name, 0 AS open_loans
FROM branches
ORDER BY name
