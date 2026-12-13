cat > answer.sql <<'SQL'
SELECT b.name, COUNT(l.id) AS open_loans
FROM branches AS b
LEFT JOIN loans AS l ON b.name = l.branch AND l.returned = 0
GROUP BY b.name
ORDER BY b.name
SQL
