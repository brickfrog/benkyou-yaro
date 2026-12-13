cat > renew.py <<'PY'
def renew(due_day, today, holds):
    if holds > 0 or today > due_day:
        return None
    return due_day + 14
PY
