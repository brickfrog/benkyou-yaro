Find a pair of indices

Implement pair_sum(values, target). Return (i, j) where i < j and values[i] + values[j] == target. Return None if no pair exists. If several pairs work, choose the smallest j, then the smallest i.

Example   [4, 2, 4, 6], target 8  →  (0, 2)
Example   [5], target 10  →  None

Keep the input unchanged. Aim for linear time on average. Run tries the visible examples. Submit checks further cases including duplicates and negative values.
