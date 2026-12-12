def pair_sum(values, target):
    # Return two distinct indices or None.
    return None


if __name__ == "__main__":
    for values, target in [([4, 2, 4, 6], 8), ([5], 10), ([3, -1, 2], 1)]:
        print(values, target, "->", pair_sum(values, target))
