cat > solution.py <<'PY'
def longest_gap(readings):
    first = {}
    longest = 0
    for index, reading in enumerate(readings):
        first.setdefault(reading, index)
        longest = max(longest, index - first[reading])
    return longest
PY
