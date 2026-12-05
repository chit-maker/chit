//! Tokens to a tree. Blocks (`{box}…{/box}`) get their children; modes and
//! items stay as leaves, because modes are on until changed and don't nest.
//!
//! Which tags open blocks isn't known to the core: the caller passes a
//! classifier built from the feature registry and the macro definitions.

use crate::diag::{self, Diag, Span};
use crate::syntax::{Tag, Tok};

#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Text(String, Span),
    /// `{$name}` in text.
    Param(String, Span),
    Newline {
        blank: bool,
        tags_only: bool,
    },
    /// A leaf tag: a mode, an item, or a self-closed block.
    Tag(Tag),
    /// `{/name}` that didn't close a block: the end of a mode.
    Close(Tag),
    /// A block with its children.
    Elem(Tag, Vec<Node>),
}

/// Does this opening tag start a block (with a body and a closing tag)?
pub type Classifier<'a> = dyn Fn(&Tag) -> bool + 'a;

/// Blocks nested deeper than [`crate::limits::MAX_DEPTH`] are reported
/// once; past it, the blocks that open and their closing tags are left
/// out, so the tree is never deeper than that.
pub fn build(toks: Vec<Tok>, is_block: &Classifier, diags: &mut Vec<Diag>) -> Vec<Node> {
    // Each frame: the opening tag and the children collected so far.
    let mut stack: Vec<(Option<Tag>, Vec<Node>)> = vec![(None, Vec::new())];
    // Blocks left out past the deepest, by name, so their closing tags are too.
    let mut left_out: Vec<String> = Vec::new();
    for t in toks {
        match t {
            Tok::Text(s, sp) => stack.last_mut().unwrap().1.push(Node::Text(s, sp)),
            Tok::Param(p, sp) => stack.last_mut().unwrap().1.push(Node::Param(p, sp)),
            Tok::Newline { blank, tags_only } => stack
                .last_mut()
                .unwrap()
                .1
                .push(Node::Newline { blank, tags_only }),
            Tok::Tag(tag) if tag.name == "--" => {
                // A comment. Its line is already marked tags-only.
            }
            Tok::Tag(tag) if tag.closing => {
                let pos = stack
                    .iter()
                    .rposition(|(o, _)| o.as_ref().is_some_and(|o| o.name == tag.name));
                match pos {
                    Some(p) => {
                        while stack.len() - 1 > p {
                            let (open, kids) = stack.pop().unwrap();
                            let open = open.unwrap();
                            diags.push(
                                Diag::error(
                                    diag::UNCLOSED,
                                    open.span.clone(),
                                    format!(
                                        "`{}` is not closed before `{{/{}}}`",
                                        open.name, tag.name
                                    ),
                                )
                                .note(tag.span.clone(), format!("`{{/{}}}` is here", tag.name))
                                .help(format!("add `{{/{}}}`", open.name)),
                            );
                            stack.last_mut().unwrap().1.push(Node::Elem(open, kids));
                        }
                        let (open, kids) = stack.pop().unwrap();
                        stack
                            .last_mut()
                            .unwrap()
                            .1
                            .push(Node::Elem(open.unwrap(), kids));
                    }
                    None => match left_out.iter().rposition(|n| *n == tag.name) {
                        Some(k) => {
                            left_out.remove(k);
                        }
                        None => stack.last_mut().unwrap().1.push(Node::Close(tag)),
                    },
                }
            }
            Tok::Tag(tag) => {
                if !tag.self_closing && is_block(&tag) {
                    if stack.len() > crate::limits::MAX_DEPTH {
                        if left_out.is_empty() {
                            diags.push(crate::expand::nested_too_deep(tag.span.clone()));
                        }
                        left_out.push(tag.name.clone());
                        continue;
                    }
                    stack.push((Some(tag), Vec::new()));
                } else {
                    stack.last_mut().unwrap().1.push(Node::Tag(tag));
                }
            }
        }
    }
    while stack.len() > 1 {
        let (open, kids) = stack.pop().unwrap();
        let open = open.unwrap();
        diags.push(
            Diag::error(
                diag::UNCLOSED,
                open.span.clone(),
                format!("`{}` is never closed", open.name),
            )
            .help(format!("add `{{/{}}}` where it should end", open.name)),
        );
        stack.last_mut().unwrap().1.push(Node::Elem(open, kids));
    }
    stack.pop().unwrap().1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::{read, Delimiters};

    fn tree(src: &str) -> (Vec<Node>, Vec<Diag>) {
        let mut d = Vec::new();
        let toks = read(src, &Delimiters::default(), None, &mut d);
        let n = build(toks, &|t: &Tag| t.name == "box", &mut d);
        (n, d)
    }

    #[test]
    fn blocks_nest_modes_dont() {
        let (n, d) = tree("{bold}a{box}b{/box}{/bold}");
        assert!(d.is_empty());
        assert!(matches!(&n[0], Node::Tag(t) if t.name == "bold"));
        assert!(matches!(&n[2], Node::Elem(t, k) if t.name == "box" && k.len() == 1));
        assert!(matches!(&n[3], Node::Close(t) if t.name == "bold"));
    }

    #[test]
    fn unclosed_block_reported() {
        let (n, d) = tree("{box}a");
        assert_eq!(d[0].code, diag::UNCLOSED);
        assert!(matches!(&n[0], Node::Elem(..)));
    }
}
