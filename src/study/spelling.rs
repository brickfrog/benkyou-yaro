//! One pre-grade confirmation. No fuzzy match can earn credit.
use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

/// Both strings have already gone through the same normalization as grading.
/// Avoid treating short symbols, formulas, numbers or identifiers as typos.
pub(super) fn close(got: &str, expected: &str) -> bool {
    let word = |s: &str| {
        s.chars()
            .all(|c| c.is_alphabetic() || c == ' ' || is_combining_mark(c))
    };
    if !word(got) || !word(expected) {
        return false;
    }
    let mut a: Vec<_> = got.chars().collect();
    let mut b: Vec<_> = expected.chars().collect();
    if a.len() > b.len() {
        std::mem::swap(&mut a, &mut b);
    }
    if a.len() < 2 {
        return false;
    }
    if got
        .nfd()
        .filter(|&c| !is_combining_mark(c))
        .eq(expected.nfd().filter(|&c| !is_combining_mark(c)))
    {
        return got != expected;
    }
    if b.len() < 4 || b.len() - a.len() > 1 {
        return false;
    }
    let first = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    if a.len() < b.len() {
        return a[first..] == b[first + 1..];
    }
    first < a.len()
        && (a[first + 1..] == b[first + 1..]
            || (first + 1 < a.len()
                && a[first] == b[first + 1]
                && a[first + 1] == b[first]
                && a[first + 2..] == b[first + 2..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_narrow_spelling_errors_are_candidates() {
        for s in ["kāfē", "kāfēii", "kāfiē", "kāfēa", "kafei"] {
            assert!(close(s, "kāfēi"), "{s}");
        }
        assert!(close("cha", "chá"));
        assert!(close("猫猫猫猫", "猫猫猫狗"));
        for (s, t) in [
            ("CO", "Co"),
            ("g/mol", "g/molx"),
            ("room 1", "room 2"),
            ("form", "froms"),
            ("cat", "car"),
            ("kefei", "kāfēi"),
            ("pinyin", "pinyin"),
        ] {
            assert!(!close(s, t), "{s}");
        }
    }
}
