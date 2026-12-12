cat > solution.py <<'PY'
def pair_sum(values, target):
    first = {}
    for j, value in enumerate(values):
        needed = target - value
        if needed in first:
            return first[needed], j
        first.setdefault(value, j)
    return None
PY
