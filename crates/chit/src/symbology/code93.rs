//! Code 93: full ASCII, through 43 characters and four shifts, with two
//! check characters.

use super::digit_widths;

/// The 47 characters' widths (the last four are the shifts), then
/// start/stop.
const C93: [&str; 48] = [
    "131112", "111213", "111312", "111411", "121113", "121212", "121311", "111114", "131211",
    "141111", "211113", "211212", "211311", "221112", "221211", "231111", "112113", "112212",
    "112311", "122112", "132111", "111123", "111222", "111321", "121122", "131121", "212112",
    "212211", "211122", "211221", "221121", "222111", "112122", "112221", "122121", "123111",
    "121131", "311112", "311211", "321111", "112131", "113121", "211131", "121221", "312111",
    "311121", "122211", "111141",
];
const CHARS: &str = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ-. $/+%";
const DOLLAR: usize = 43;
const PERCENT: usize = 44;
const SLASH: usize = 45;
const PLUS: usize = 46;
const START_STOP: usize = 47;

/// The values for one ASCII byte: itself, or a shift and a letter. `None`
/// above ASCII.
pub fn values(b: u8) -> Option<Vec<usize>> {
    let letter = |c: u8| CHARS.find(c as char).unwrap();
    let pair = |shift: usize, c: u8| Some(vec![shift, letter(c)]);
    match b {
        b'0'..=b'9' | b'A'..=b'Z' | b'-' | b'.' | b' ' | b'$' | b'/' | b'+' | b'%' => {
            Some(vec![letter(b)])
        }
        b'a'..=b'z' => pair(PLUS, b - 32),
        1..=26 => pair(DOLLAR, b'A' + b - 1),
        27..=31 => pair(PERCENT, b'A' + b - 27),
        0 => pair(PERCENT, b'U'),
        b'!'..=b',' => pair(SLASH, b'A' + b - b'!'),
        b':' => pair(SLASH, b'Z'),
        b';'..=b'?' => pair(PERCENT, b'F' + b - b';'),
        b'@' => pair(PERCENT, b'V'),
        b'['..=b'_' => pair(PERCENT, b'K' + b - b'['),
        b'`' => pair(PERCENT, b'W'),
        b'{'..=0x7F => pair(PERCENT, b'P' + b - b'{'),
        _ => None,
    }
}

/// The symbol of data `vals` (from [`values`]): start, the data, its two
/// check characters, stop, and the terminating bar.
pub fn modules(mut vals: Vec<usize>) -> Vec<bool> {
    for limit in [20, 15] {
        let sum: usize = vals
            .iter()
            .rev()
            .enumerate()
            .map(|(i, v)| v * (i % limit + 1))
            .sum();
        vals.push(sum % 47);
    }
    let mut m = Vec::new();
    digit_widths(C93[START_STOP], &mut m);
    for &v in &vals {
        digit_widths(C93[v], &mut m);
    }
    digit_widths(C93[START_STOP], &mut m);
    m.push(true);
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks() {
        // "TEST93" has check characters `+` (41) and `6`.
        let vals = b"TEST93".iter().flat_map(|&b| values(b).unwrap()).collect();
        let m = modules(vals);
        let symbol = |v: usize| {
            let mut m = Vec::new();
            digit_widths(C93[v], &mut m);
            m
        };
        assert_eq!(m.len(), 10 * 9 + 1);
        assert_eq!(m[7 * 9..8 * 9], symbol(41));
        assert_eq!(m[8 * 9..9 * 9], symbol(6));
    }
}
