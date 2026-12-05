//! EAN-13, EAN-8, UPC-A and UPC-E: digits only, the last a check digit.

use super::bits;

/// The digits of `s`, or `None` if it has anything else.
pub fn digits(s: &str) -> Option<Vec<usize>> {
    s.chars()
        .map(|c| c.to_digit(10).map(|d| d as usize))
        .collect()
}

/// The check digit for `d`: weights 3, 1, 3, ... from the right.
pub fn check_digit(d: &[usize]) -> usize {
    let sum: usize = d
        .iter()
        .rev()
        .enumerate()
        .map(|(i, &x)| x * if i % 2 == 0 { 3 } else { 1 })
        .sum();
    (10 - sum % 10) % 10
}

/// Each digit's seven modules: left-hand odd (`L`) and even (`G`) parity,
/// and right-hand (`R`).
const L: [&str; 10] = [
    "0001101", "0011001", "0010011", "0111101", "0100011", "0110001", "0101111", "0111011",
    "0110111", "0001011",
];
const G: [&str; 10] = [
    "0100111", "0110011", "0011011", "0100001", "0011101", "0111001", "0000101", "0010001",
    "0001001", "0010111",
];
const R: [&str; 10] = [
    "1110010", "1100110", "1101100", "1000010", "1011100", "1001110", "1010000", "1000100",
    "1001000", "1110100",
];

/// EAN-13's left-hand parities, by its first digit, which isn't drawn.
const PARITY: [&str; 10] = [
    "LLLLLL", "LLGLGG", "LLGGLG", "LLGGGL", "LGLLGG", "LGGLLG", "LGGGLL", "LGLGLG", "LGLGGL",
    "LGGLGL",
];

/// UPC-E parity for number system 0, by check digit (`E` even, `O` odd);
/// number system 1 swaps them.
const UPCE_PARITY: [&str; 10] = [
    "EEEOOO", "EEOEOO", "EEOOEO", "EEOOOE", "EOEEOO", "EOOEEO", "EOOOEE", "EOEOEO", "EOEOOE",
    "EOOEOE",
];

/// EAN-13 of 13 digits, check digit included: 95 modules.
pub fn ean13(d: &[usize]) -> Vec<bool> {
    let mut m = bits("101");
    let par = PARITY[d[0]];
    for (i, &x) in d[1..7].iter().enumerate() {
        m.extend(bits(if par.as_bytes()[i] == b'L' {
            L[x]
        } else {
            G[x]
        }));
    }
    m.extend(bits("01010"));
    for &x in &d[7..13] {
        m.extend(bits(R[x]));
    }
    m.extend(bits("101"));
    m
}

/// UPC-A of 12 digits: EAN-13 with a leading 0.
pub fn upca(d: &[usize]) -> Vec<bool> {
    ean13(&[&[0], d].concat())
}

/// EAN-8 of 8 digits, check digit included: 67 modules.
pub fn ean8(d: &[usize]) -> Vec<bool> {
    let mut m = bits("101");
    for &x in &d[0..4] {
        m.extend(bits(L[x]));
    }
    m.extend(bits("01010"));
    for &x in &d[4..8] {
        m.extend(bits(R[x]));
    }
    m.extend(bits("101"));
    m
}

/// UPC-E's six digits from a UPC-A number system, manufacturer and
/// product, if it can be zero-suppressed.
pub fn upce_compress(a: &[usize]) -> Option<[usize; 6]> {
    let (m, p) = (&a[1..6], &a[6..11]);
    let product: usize = p.iter().fold(0, |n, &d| n * 10 + d);
    if m[3] == 0 && m[4] == 0 && m[2] <= 2 && product <= 999 {
        Some([m[0], m[1], p[2], p[3], p[4], m[2]])
    } else if m[3] == 0 && m[4] == 0 && product <= 99 {
        Some([m[0], m[1], m[2], p[3], p[4], 3])
    } else if m[4] == 0 && product <= 9 {
        Some([m[0], m[1], m[2], m[3], p[4], 4])
    } else if (5..=9).contains(&product) {
        Some([m[0], m[1], m[2], m[3], m[4], p[4]])
    } else {
        None
    }
}

/// The UPC-A number (11 digits, no check digit) a UPC-E code stands for.
pub fn upce_expand(ns: usize, e: &[usize]) -> Vec<usize> {
    let mut a = vec![ns];
    match e[5] {
        0..=2 => a.extend([e[0], e[1], e[5], 0, 0, 0, 0, e[2], e[3], e[4]]),
        3 => a.extend([e[0], e[1], e[2], 0, 0, 0, 0, 0, e[3], e[4]]),
        4 => a.extend([e[0], e[1], e[2], e[3], 0, 0, 0, 0, 0, e[4]]),
        _ => a.extend([e[0], e[1], e[2], e[3], e[4], 0, 0, 0, 0, e[5]]),
    }
    a
}

/// UPC-E of number system `ns` (0 or 1) and six digits: its 51 modules,
/// and its check digit, which is the expanded UPC-A's and is drawn only
/// in the parities.
pub fn upce(ns: usize, six: &[usize]) -> (Vec<bool>, usize) {
    let check = check_digit(&upce_expand(ns, six));
    let parity = UPCE_PARITY[check].as_bytes();
    let mut m = bits("101");
    for (i, &x) in six.iter().enumerate() {
        let even = (parity[i] == b'E') == (ns == 0);
        m.extend(bits(if even { G[x] } else { L[x] }));
    }
    m.extend(bits("010101"));
    (m, check)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upce_round_trips() {
        // 0 123456 5 is UPC-A 0 12345 00006 5.
        assert_eq!(
            upce_expand(0, &[1, 2, 3, 4, 5, 6]),
            [0, 1, 2, 3, 4, 5, 0, 0, 0, 0, 6]
        );
        assert_eq!(
            upce_compress(&[0, 1, 2, 3, 4, 5, 0, 0, 0, 0, 6]),
            Some([1, 2, 3, 4, 5, 6])
        );
        let (m, check) = upce(0, &[1, 2, 3, 4, 5, 6]);
        assert_eq!((m.len(), check), (51, 5));
    }

    #[test]
    fn check_digits() {
        assert_eq!(check_digit(&digits("400638133393").unwrap()), 1);
        assert_eq!(check_digit(&digits("03600029145").unwrap()), 2);
    }
}
