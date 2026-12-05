//! Code 39: capitals, digits, space and `- . $ / + %`, between `*` start
//! and stop characters.

/// Each character's five bars and four spaces, narrow or wide, starting
/// with a bar.
const C39: &[(char, &str)] = &[
    ('0', "nnnwwnwnn"),
    ('1', "wnnwnnnnw"),
    ('2', "nnwwnnnnw"),
    ('3', "wnwwnnnnn"),
    ('4', "nnnwwnnnw"),
    ('5', "wnnwwnnnn"),
    ('6', "nnwwwnnnn"),
    ('7', "nnnwnnwnw"),
    ('8', "wnnwnnwnn"),
    ('9', "nnwwnnwnn"),
    ('A', "wnnnnwnnw"),
    ('B', "nnwnnwnnw"),
    ('C', "wnwnnwnnn"),
    ('D', "nnnnwwnnw"),
    ('E', "wnnnwwnnn"),
    ('F', "nnwnwwnnn"),
    ('G', "nnnnnwwnw"),
    ('H', "wnnnnwwnn"),
    ('I', "nnwnnwwnn"),
    ('J', "nnnnwwwnn"),
    ('K', "wnnnnnnww"),
    ('L', "nnwnnnnww"),
    ('M', "wnwnnnnwn"),
    ('N', "nnnnwnnww"),
    ('O', "wnnnwnnwn"),
    ('P', "nnwnwnnwn"),
    ('Q', "nnnnnnwww"),
    ('R', "wnnnnnwwn"),
    ('S', "nnwnnnwwn"),
    ('T', "nnnnwnwwn"),
    ('U', "wwnnnnnnw"),
    ('V', "nwwnnnnnw"),
    ('W', "wwwnnnnnn"),
    ('X', "nwnnwnnnw"),
    ('Y', "wwnnwnnnn"),
    ('Z', "nwwnwnnnn"),
    ('-', "nwnnnnwnw"),
    ('.', "wwnnnnwnn"),
    (' ', "nwwnnnwnn"),
    ('$', "nwnwnwnnn"),
    ('/', "nwnwnnnwn"),
    ('+', "nwnnnwnwn"),
    ('%', "nnnwnwnwn"),
    ('*', "nwnnwnwnn"),
];

/// How many modules a wide element is. 3:1 is the top of the allowed
/// 2:1-3:1, and the easiest to scan.
const WIDE: usize = 3;

/// `data` between `*` start and stop, a narrow space between characters.
/// `None` if it has a character Code 39 hasn't.
pub fn modules(data: &str) -> Option<Vec<bool>> {
    let mut m = Vec::new();
    for (k, c) in std::iter::once('*')
        .chain(data.chars())
        .chain(std::iter::once('*'))
        .enumerate()
    {
        let (_, pat) = C39.iter().find(|(ch, _)| *ch == c)?;
        if k > 0 {
            m.push(false);
        }
        super::widths(pat.chars().map(|e| if e == 'w' { WIDE } else { 1 }), &mut m);
    }
    Some(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_is_sound() {
        // 43 characters plus `*`, each with three wide elements, all different.
        assert_eq!(C39.len(), 44);
        for (c, p) in C39 {
            assert_eq!(p.len(), 9, "{c}");
            assert_eq!(p.matches('w').count(), 3, "{c}");
        }
        let mut pats: Vec<&str> = C39.iter().map(|(_, p)| *p).collect();
        pats.sort();
        pats.dedup();
        assert_eq!(pats.len(), 44);
    }

    #[test]
    fn a_is_drawn() {
        // `*A*` with 2:1 wide elements is 100101101101 0 110101001011 0 100101101101;
        // at 3:1 each wide element is one module wider.
        let m: String = modules("A")
            .unwrap()
            .iter()
            .map(|&b| if b { '1' } else { '0' })
            .collect();
        assert_eq!(
            m,
            "100010111011101 0 111010100010111 0 100010111011101".replace(' ', "")
        );
    }
}
