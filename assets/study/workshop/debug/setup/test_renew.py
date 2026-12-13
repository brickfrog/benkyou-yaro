from renew import renew

for values, expected in [((20, 20, 0), 34), ((20, 12, 0), 34)]:
    actual = renew(*values)
    label = "PASS" if actual == expected else "FAIL"
    print(f"{label}  renew{values} returned {actual}, expected {expected}")
