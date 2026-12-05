//! The `dir` mode's reference page. What the mode does is in
//! [`crate::modes`] (the value), [`crate::writing`] (the bidirectional
//! algorithm) and the layout of tables, leaders and boxes; this folder
//! holds the page, its examples and the mode's tests.

use super::{ModePage, ModeValue};

pub const PAGE: ModePage = ModePage {
    name: "dir",
    summary: "Which way a paragraph runs: the way of its first letter, right to left, or left to right.",
    about: "A mode, on until changed: `{dir=rtl}…{/dir}`, or on a block's opening tag (`{table dir=ltr}`, \
`{box dir=rtl}`), where it applies inside the block. It gives the Unicode Bidirectional Algorithm a paragraph's \
direction, and so says where a line starts and which way tables, leaders and box titles run.\n\n\
The letters in a line look after themselves, whatever `dir` says: Hebrew and Arabic read right to left, and numbers \
and English words in them left to right. The [Languages](languages.md) page is about writing them: the fonts that draw \
them, [Joined writing](languages.md#joined-writing) for Arabic's letters, and \
[Right-to-left lines](languages.md#right-to-left-lines) for the order to type them in, numbers, brackets and wrapping.",
    values: &[
        ModeValue {
            value: "auto",
            doc: "The way of the paragraph's first letter that has a direction: a line that starts with Hebrew or Arabic runs right to left, any other left to right.",
            detail: "Digits, punctuation and spaces have no direction, so `12 כוסות קפה` runs right to left, and \
`Coffee קפה` left to right, its Hebrew word turned in its place. A right-to-left line with no alignment set prints at \
the right. A table decides once, from all its cells, and its cells follow it (see [Tables](#tables)); a box's title from its own letters.",
        },
        ModeValue {
            value: "rtl",
            doc: "Right to left, whatever the letters. The right is the start, and tables, leaders and box titles are mirrored.",
            detail: "A line that starts with an English word or a number still starts at the right: \
`Total{leader}12.00` has `Total` at the right and the price at the left. An English line keeps its own order; with \
a Hebrew word in it, its parts run from the right. Anything not aligned otherwise sits at the right: text, a table, \
a box, a picture, a shorter rule.",
        },
        ModeValue {
            value: "ltr",
            doc: "Left to right, whatever the letters.",
            detail: "A Hebrew line keeps the written order of its parts, at the left: what's before a `{leader}` is at \
the left, and a number after a Hebrew word is to its right. Each Hebrew word still reads right to left.",
        },
    ],
    sections: &[
        (
            "Alignment",
            "Under `{dir=rtl}` the right is the start: a line, and anything else not aligned otherwise (a table, a box, \
a picture, a shorter rule), sits at the right. An alignment that's set wins: `{center}` and `{right}` work as \
anywhere, and `{left}` puts a line at the left. A justified paragraph runs from the right, and its last line sits at \
the right.\n\n\
With `auto`, only what runs right to left starts at the right: a Hebrew or Arabic line, or a table that runs right to \
left. The rest stays at the left.",
            "alignment",
        ),
        (
            "Setting it mid-line",
            "A line runs one way. It takes the direction in force when its first text goes on, or the last one set on \
it, as it does an alignment: `{dir=rtl}` anywhere in a line turns the whole line, and a `{/dir}` before the line ends \
doesn't turn it back. To run part of a line the other way, isolate it with direction marks (see \
[Direction marks](#direction-marks)).",
            "mid-line",
        ),
        (
            "Leaders",
            "In a right-to-left line, what's written before `{leader}` prints at the right and what's after it at the \
left, each part in its own order: `קפה{leader}12.50`, and under `{dir=rtl}` `Total{leader}32.50`, have the item at \
the right and the price at the left. Under `{dir=ltr}` they're in the order written, even in Hebrew. A table column's \
`leader=` goes with its column (see [Tables](#tables)).",
            "leaders",
        ),
        (
            "Tables",
            "A table runs one way for all its rows, decided once: right to left under `{dir=rtl}`, on the table or round \
it; left to right under `{dir=ltr}`; and with `auto`, the way of the first letter with a direction in its cells, read \
row by row in the order written. So a table whose first cell is a number and whose next is Hebrew runs right to left, \
and one whose first word is English runs left to right, Hebrew cells and all.\n\n\
A table running right to left is mirrored: the first column written is at the right, and each column's width, \
alignment, `leader=` and padding go with it; spans, the border and the lines between cells follow their cells, so it \
prints as written, turned to read from the right. The table sits at the right unless it's aligned; \
`{table dir=ltr}` keeps the columns in the order written.\n\n\
The table is one unit: its cells run the way it does. In a table running right to left, a cell's text starts at the \
right of the cell, and a column's `leader=` fills to the left, towards the next column. In one running left to right, \
every cell starts at the left, a Hebrew one too: `קפה הפוך` has its dots after it, like `Muffin`, its letters still \
reading right to left. To run one cell, or a row, the other way, give it its own `dir`: `{cell dir=rtl}שוקו חם{/cell}` \
starts at the right of its column, its dots to the left. A row's or cell's `dir` sets its text's direction, not the \
columns'.",
            "tables",
        ),
        (
            "Box titles",
            "A box's title starts at the right, unless `title-align` is given: under `{dir=rtl}` (on the box or round \
it), or with `auto` when the title starts with Hebrew or Arabic. Under `{dir=ltr}` a Hebrew title starts at the left. \
The box itself sits where the direction round it puts it, whatever its own `dir`: at the right under `{dir=rtl}`.",
            "box-titles",
        ),
        (
            "What isn't mirrored",
            "Sides that options name are the paper's. The `left` and `right` of a box's or a cell's `pad=`, and of a \
cell's `lines=`, are the paper's left and right in any direction: here the box's wider padding and the `Item` cell's \
are at the left. Pictures and codes aren't flipped: under `{dir=rtl}` they only sit at the right.",
            "not-mirrored",
        ),
        (
            "Direction marks",
            "Invisible characters that steer the algorithm are read as it says, and print nothing: the right-to-left \
and left-to-right marks (RLM U+200F, LRM U+200E, and the Arabic letter mark U+061C), the isolates (LRI U+2066, RLI \
U+2067 and FSI U+2068, each closed by PDI U+2069), and the older embeddings and overrides (LRE, RLE, LRO, RLO, closed \
by PDF; U+202A–U+202E). An RLM after a closing `!` keeps it with the Hebrew before it; an RLM first makes a line \
right to left under `auto`; an LRI before an English name and a PDI after it keep it whole, with its `!`, in a Hebrew \
line. A line of only marks prints nothing.\n\n\
A mark lasts to the end of its paragraph, or to its PDF or PDI, on the lines it wraps onto too. A parameter's value \
and a macro's argument are isolated in text as if between FSI and PDI, so a direction in them stays in them (see \
[`{params}`](params.md#names-and-values)). Under `auto`, isolated text doesn't decide a line's direction unless \
nothing outside an isolate does: a line that's only a Hebrew name runs right to left, but `{$name} paid 12.50` runs \
left to right, as its English says.",
            "direction-marks",
        ),
    ],
    since: "0.5.0",
};
