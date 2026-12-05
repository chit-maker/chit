//! ITF (Interleaved 2 of 5): pairs of digits, the first in the bars and
//! the second in the spaces.

/// Each digit's five elements, narrow or wide.
const ITF: [&str; 10] = [
    "nnwwn", "wnnnw", "nwnnw", "wwnnn", "nnwnw", "wnwnn", "nwwnn", "nnnww", "wnnwn", "nwnwn",
];

/// An even number of digits, with start and stop, wide elements 3 modules.
pub fn modules(d: &[usize]) -> Vec<bool> {
    let mut m = vec![true, false, true, false];
    for pair in d.chunks(2) {
        let (a, b) = (ITF[pair[0]].as_bytes(), ITF[pair[1]].as_bytes());
        for k in 0..5 {
            m.extend(std::iter::repeat_n(true, if a[k] == b'w' { 3 } else { 1 }));
            m.extend(std::iter::repeat_n(false, if b[k] == b'w' { 3 } else { 1 }));
        }
    }
    m.extend([true, true, true, false, true]);
    m
}
