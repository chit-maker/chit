//! Codabar (NW-7): digits and `- $ : / . +`, between start and stop
//! characters A-D, which are part of the data.

/// Four bars and three spaces each, `1` wide.
const CODABAR: &[(char, &str)] = &[
    ('0', "0000011"),
    ('1', "0000110"),
    ('2', "0001001"),
    ('3', "1100000"),
    ('4', "0010010"),
    ('5', "1000010"),
    ('6', "0100001"),
    ('7', "0100100"),
    ('8', "0110000"),
    ('9', "1001000"),
    ('-', "0001100"),
    ('$', "0011000"),
    (':', "1000101"),
    ('/', "1010001"),
    ('.', "1010100"),
    ('+', "0010101"),
    ('A', "0011010"),
    ('B', "0101001"),
    ('C', "0001011"),
    ('D', "0001110"),
];

/// `text` as it is, either case, a narrow space between characters and
/// wide elements 3 modules. `Err` gives the first character (in capitals)
/// Codabar hasn't.
pub fn modules(text: &str) -> Result<Vec<bool>, char> {
    let mut m = Vec::new();
    for (k, c) in text.chars().enumerate() {
        let c = c.to_ascii_uppercase();
        let (_, pat) = CODABAR.iter().find(|(ch, _)| *ch == c).ok_or(c)?;
        if k > 0 {
            m.push(false);
        }
        super::widths(pat.chars().map(|e| if e == '1' { 3 } else { 1 }), &mut m);
    }
    Ok(m)
}
