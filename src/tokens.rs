/// A range of bytes in the source text, used to say where something came from.
///
/// `start` is inclusive and `end` is exclusive, so `&src[span.start..span.end]`
/// is exactly the text the span covers. Both are byte offsets, not character
/// counts; use [`line_col`] to turn an offset into a human-readable position.
#[derive(Eq, PartialEq, Debug, Clone, Copy)]
pub struct Span {
    /// The start of the range.
    pub start: usize,
    /// The end of the range (exclusive).
    pub end: usize,
}

/// Reads TOML source one character at a time.
///
/// The tokenizer borrows the source and keeps a byte offset into it. The
/// offset only ever moves forward and always lands on a UTF-8 character
/// boundary, so it can be used to slice the source or to build a [`Span`].
///
/// A `\r\n` pair is treated as a single `'\n'`, so code built on top never
/// has to handle Windows line endings separately.
pub struct Tokenizer<'a> {
    src: &'a str,
    pos: usize,
}

impl<'a> Tokenizer<'a> {
    pub fn new(src: &'a str) -> Tokenizer<'a> {
        let mut t = Self { src, pos: 0 };
        // Eat utf-8 BOM
        t.eatc('\u{feff}');
        t
    }

    fn peek_char(&self) -> Option<char> {
        let rest = &self.src[self.pos..];
        if rest.starts_with("\r\n") {
            return Some('\n');
        }
        rest.chars().next()
    }
    /// Takes the next char. A `\r\n` pair is returned as a single `'\n'`,
    /// so the rest of the tokenizer never sees `\r` before a newline.
    fn bump_char(&mut self) -> Option<char> {
        let rest = &self.src[self.pos..];
        if rest.starts_with("\r\n") {
            self.pos += 2;
            return Some('\n');
        }
        let c = rest.chars().next()?;
        self.pos += c.len_utf8();
        Some(c)
    }

    fn eatc(&mut self, c: char) -> bool {
        if self.peek_char() == Some(c) {
            self.bump_char();
            return true;
        }
        false
    }
}

/// Converts a byte `offset` in `src` into a 1-indexed `(line, col)` position.
///
/// `col` counts Unicode scalar values (`char`s) from the start of the line,
/// rather than raw bytes.
///
/// # Panics
///
/// Panics if `offset` is greater than `src.len()` or does not lie on a UTF-8
/// character boundary.
fn line_col(src: &str, offset: usize) -> (usize, usize) {
    let mut line = 1;
    let mut col = 1;

    for ch in src[..offset].chars() {
        if ch == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }

    (line, col)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_col_works() {
        let src = "a = 1\nbb = x";
        assert_eq!(line_col(src, 0), (1, 1)); // 'a'
        assert_eq!(line_col(src, 4), (1, 5)); // '1'
        assert_eq!(line_col(src, 6), (2, 1)); // first 'b'
        assert_eq!(line_col(src, 11), (2, 6)); // 'x'
    }

    #[test]
    fn line_col_edge_cases() {
        assert_eq!(line_col("", 0), (1, 1)); // empty input
        assert_eq!(line_col("ab", 2), (1, 3)); // offset at the very end
        assert_eq!(line_col("a\n", 2), (2, 1)); // just after a trailing newline
        assert_eq!(line_col("é = 1", 3), (1, 3)); // é is 2 bytes but 1 column
        assert_eq!(line_col("a\r\nb", 3), (2, 1)); // \r\n: the \n resets the column
    }

    #[test]
    #[should_panic]
    fn line_col_panics_inside_a_char() {
        line_col("é", 1); // byte 1 is in the middle of é
    }

    #[test]
    fn peek_reads_without_advancing() {
        let t = Tokenizer::new("abc");
        assert_eq!(t.peek_char(), Some('a'));
        assert_eq!(t.peek_char(), Some('a'));
        assert_eq!(t.pos, 0);
    }

    #[test]
    fn peek_follows_pos() {
        let mut t = Tokenizer::new("abc");

        t.pos = 1;
        assert_eq!(t.peek_char(), Some('b'));

        t.pos = 2;
        assert_eq!(t.peek_char(), Some('c'));

        t.pos = 3;
        assert_eq!(t.peek_char(), None);
    }

    #[test]
    fn peek_uses_byte_offsets_for_utf8() {
        // 'é' takes 2 bytes in UTF-8, not 1
        let mut t = Tokenizer::new("éa");

        let ch = t.peek_char().unwrap();
        assert_eq!(ch, 'é');
        assert_eq!(ch.len_utf8(), 2);

        // Advancing by len_utf8() lands cleanly on 'a'
        // (Setting p.pos = 1 instead would panic at runtime!)
        t.pos += ch.len_utf8();
        assert_eq!(t.peek_char(), Some('a'));
    }

    #[test]
    fn bump_advances_pos_by_bytes() {
        let mut t = Tokenizer::new("a\né");

        assert_eq!(t.bump_char(), Some('a'));
        assert_eq!(t.pos, 1);

        assert_eq!(t.bump_char(), Some('\n'));
        assert_eq!(t.pos, 2);

        assert_eq!(t.bump_char(), Some('é'));
        assert_eq!(t.pos, 4);

        assert_eq!(t.bump_char(), None);
        assert_eq!(t.pos, 4);
    }

    #[test]
    fn eatc_only_eats_on_match() {
        let mut tok = Tokenizer::new("a = 1");

        // wrong char: returns false, doesn't move
        assert!(!tok.eatc('x'));
        assert_eq!(tok.peek_char(), Some('a'));

        // right char: returns true, moves past it
        assert!(tok.eatc('a'));
        assert_eq!(tok.peek_char(), Some(' '));
    }
}
