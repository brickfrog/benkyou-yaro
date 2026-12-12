"""Compare small inputs with the direct, independent definition."""
import itertools
import json


def reference(xs, target):
    for j, value in enumerate(xs):
        for i in range(j):
            if xs[i] + value == target:
                return (i, j)
    return None


def inputs():
    yield [5], 10
    yield [4, 2, 4, 6], 8
    yield [2, 2, 3], 5
    yield [4, 1, 3, 0], 4
    yield [100, -90, -80, 0], -80
    for size in range(6):
        for row in itertools.product([-1, 0, 2], repeat=size):
            for target in range(-2, 5):
                yield list(row), target


def check():
    from work.solution import pair_sum as solve
    passed = total = 0
    detail = ""
    for args in inputs():
        before = args[0].copy()
        total += 1
        expected = reference(*args)
        result = solve(*args)
        if args[0] != before:
            return 0, "The function changed the input list. Keep its original order and contents."
        if result == expected and type(result) is type(expected) and (result is None or all(type(i) is int for i in result)):
            passed += 1
        elif not detail:
            detail = f"For {args!r}, expected {expected!r} but got {result!r}."[:400]
    return passed / total, f"{passed} of {total} cases passed. " + (detail or "Now explain your time and space costs.")


try:
    score, message = check()
except Exception as exc:
    score, message = 0, f"{type(exc).__name__}: {exc}"[:400]

with open("out/reward.json", "w", encoding="utf-8") as dest:
    json.dump({"correctness": score, "detail": message}, dest)
