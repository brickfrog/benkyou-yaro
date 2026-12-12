"""Compare small inputs with the direct, independent definition."""
import itertools
import json


def reference(xs):
    return max((j - i for j in range(len(xs)) for i in range(j)
                if xs[i] == xs[j]), default=0)


def inputs():
    yield [7, 4, 7, 1, 7],
    yield [8, 9, 10],
    yield [1, 2, 0, 1, 0, 2],
    for size in range(6):
        for row in itertools.product([-1, 0, 2], repeat=size):
            yield list(row),


def check():
    from work.solution import longest_gap as solve
    passed = total = 0
    detail = ""
    for args in inputs():
        before = args[0].copy()
        total += 1
        expected = reference(*args)
        result = solve(*args)
        if args[0] != before:
            return 0, "The function changed the input list. Keep its original order and contents."
        if result == expected and type(result) is type(expected):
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
