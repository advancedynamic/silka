//! The **internal** clipboard format: copy inside the application keeps its
//! styling, copy out of it degrades to readable plain text.
//!
//! The clipboard itself belongs to `silka-platform` (INTEGRASI-NATIVE §4) and
//! this crate may not depend on it, so what lives here is only the part that is
//! genuinely ours: turning a [`Fragment`] into a string and back. The shell
//! puts [`Clipping::rich`](super::Clipping) on the pasteboard under a private
//! flavour and [`Clipping::plain`](super::Clipping) under the public one; an
//! application that has no pasteboard yet (the gallery) keeps the rich string
//! in a signal and gets the same behaviour.
//!
//! ## The format
//!
//! Deliberately dull — a line-based text format, versioned by its first line:
//!
//! ```text
//! silka-rich/1
//! #0                          a block, kind index 0 (paragraph)
//! >0,0|look                  a span: mark bits 0, link length 0, then the text
//! >0,17|https://silka.dev pages   mark bits 0, 17 bytes of link, then the text
//! ```
//!
//! A span line carries the **byte length** of its link rather than a delimiter,
//! so a URL containing the separator cannot corrupt the parse. Block text can
//! never contain a newline (that is what a block break *is*), which is what
//! makes lines safe as the outer delimiter.
//!
//! Anything that does not begin with the magic line is not ours — [`decode`]
//! answers `None` and the caller pastes it as plain text. That is the whole
//! contract with the outside world: **never** guess.

use super::document::{Block, BlockKind, Fragment, InlineStyle, Marks, Piece, Span};

/// The magic first line — the format's version.
pub const MAGIC: &str = "silka-rich/1";

/// Serialize a fragment into the internal format.
pub fn encode(fragment: &Fragment) -> String {
    let mut out = String::from(MAGIC);
    for piece in &fragment.pieces {
        out.push_str(&format!("\n#{}", kind_index(piece.kind)));
        for span in &piece.spans {
            let link = span.style.link.clone().unwrap_or_default();
            out.push_str(&format!(
                "\n>{},{}|{}{}",
                span.style.marks.bits(),
                link.len(),
                link,
                span.text
            ));
        }
    }
    out
}

/// Parse the internal format, or `None` when the text came from elsewhere.
pub fn decode(text: &str) -> Option<Fragment> {
    let mut row = text.split('\n');
    if row.next()? != MAGIC {
        return None;
    }
    let mut pieces: Vec<Piece> = Vec::new();
    for l in row {
        if let Some(remaining) = l.strip_prefix('#') {
            let kind = kind_from_index(remaining.trim().parse::<usize>().ok()?)?;
            pieces.push(Piece {
                kind,
                spans: Vec::new(),
            });
            continue;
        }
        let remaining = l.strip_prefix('>')?;
        let (header, content) = remaining.split_once('|')?;
        let (bits, length) = header.split_once(',')?;
        let bits: u8 = bits.parse().ok()?;
        let length: usize = length.parse().ok()?;
        if length > content.len() || !content.is_char_boundary(length) {
            return None;
        }
        let (link, body_text) = content.split_at(length);
        let style = InlineStyle {
            marks: marks_from_bits(bits),
            link: (!link.is_empty()).then(|| link.to_string()),
        };
        // A span line before any block line means a malformed payload; refusing
        // it is the whole point of having a format.
        pieces.last_mut()?.spans.push(Span::new(body_text, style));
    }
    if pieces.is_empty() {
        return None;
    }
    for p in &mut pieces {
        super::document::normalize(&mut p.spans);
    }
    Some(Fragment { pieces })
}

/// The blocks a fragment stands for — what `Document::from_blocks` wants.
pub fn blocks_of(fragment: &Fragment) -> Vec<Block> {
    fragment
        .pieces
        .iter()
        .map(|p| Block::new(p.kind, p.spans.clone()))
        .collect()
}

/// Marks are a bit set; only the bits we define survive a round trip.
fn marks_from_bits(bits: u8) -> Marks {
    Marks::ALL
        .iter()
        .fold(Marks::NONE, |acc, m| acc.with(*m, bits & m.bits() != 0))
}

fn kind_index(kind: BlockKind) -> usize {
    BlockKind::ALL.iter().position(|k| *k == kind).unwrap_or(0)
}

fn kind_from_index(index: usize) -> Option<BlockKind> {
    BlockKind::ALL.get(index).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece() -> Fragment {
        Fragment {
            pieces: vec![
                Piece {
                    kind: BlockKind::Heading2,
                    spans: vec![
                        Span::plain("Issue "),
                        Span::new("1.0", InlineStyle::with_marks(Marks::BOLD)),
                    ],
                },
                Piece {
                    kind: BlockKind::Bullet,
                    spans: vec![Span::new(
                        "notes",
                        InlineStyle::link("https://silka.dev/a|b"),
                    )],
                },
            ],
        }
    }

    #[test]
    fn a_round_trip_keeps_styles_and_block_kinds() {
        let origin = piece();
        let result = decode(&encode(&origin)).expect("our own format must be readable");
        assert_eq!(result, origin);
    }

    #[test]
    fn a_link_containing_the_separator_stays_intact() {
        let result = decode(&encode(&piece())).expect("readable");
        assert_eq!(
            result.pieces[1].spans[0].style.link.as_deref(),
            Some("https://silka.dev/a|b"),
        );
    }

    #[test]
    fn text_from_outside_the_app_is_rejected_not_guessed() {
        assert!(decode("good earth").is_none());
        assert!(decode("silka-rich/9\n#0").is_none());
        assert!(decode("").is_none());
    }

    #[test]
    fn plain_text_drops_the_styles_but_not_the_content() {
        assert_eq!(piece().plain_text(), "Issue 1.0\n• notes");
    }
}
