use std::borrow::Cow;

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

impl Span {
    /// Creates a span covering `start..end` (byte offsets).
    pub fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }
}

/// One meaningful piece of TOML source, such as `=`, a word, or a string.
///
/// The `'a` lifetime means tokens can *borrow* text straight from the
/// original source instead of copying it. A token therefore cannot outlive
/// the `&str` it was created from.
///
/// Whitespace and comments are kept as tokens (not thrown away) so that a
/// later stage can report exact positions or reproduce the original file.
#[derive(Debug, PartialEq, Eq)]
pub enum Token<'a> {
    LeftBracket,  // [
    RightBracket, // ]
    LeftBrace,    // {
    RightBrace,   // }
    Equals,       // =
    Comma,        // ,
    Plus,         // +
    Period,       // .
    /// A line break. Both `\n` and `\r\n` become this token.
    Newline, // \n
    Colon,        // :
    /// A bare word made of letters, digits, `_` and `-`, e.g. `name`,
    /// `dev-deps`, `true` or `123`. The tokenizer does not decide whether it
    /// is a key, number or boolean; that depends on context, so the parser
    /// decides later.
    Keylike(&'a str),
    /// A run of spaces and/or tabs (never newlines).
    Whitespace(&'a str),
    /// A comment, including the leading `#`, up to (not including) the line end.
    Comment(&'a str),
    /// A string's *value*: the content between the quotes, with the quotes
    /// removed and any escapes already resolved.
    ///
    /// - `val` is `Cow::Borrowed` when the value is identical to the source
    ///   text (no allocation), and `Cow::Owned` when escapes forced a new
    ///   `String` to be built.
    /// - `multiline` records whether it was written with triple quotes. The
    ///   parser needs this because TOML only allows single-line strings as keys.
    ///
    /// The token's [`Span`] still covers the quotes, so error messages can
    /// point at the whole string as written.
    String {
        val: Cow<'a, str>,
        multiline: bool,
    },
}

/// A tokenizing failure: what went wrong ([`TokenErrorKind`]) and where ([`Span`]).
#[derive(Debug, PartialEq, Eq)]
pub struct TokenError {
    /// The part of the source the error is about.
    pub span: Span,
    /// What kind of error it is.
    pub kind: TokenErrorKind,
}

impl TokenError {
    /// Creates an error of `kind` pointing at `span`.
    pub fn new(span: Span, kind: TokenErrorKind) -> Self {
        Self { span, kind }
    }
}

/// The ways tokenizing can fail.
#[derive(Debug, PartialEq, Eq)]
pub enum TokenErrorKind {
    /// A character that cannot start any token, e.g. `@`.
    Unexpected(char),
    /// A string was opened but never closed (end of input, or a line break
    /// inside a single-line string).
    UnterminatedString,
    /// A run of more than 5 quote characters in a multiline string. Up to 2
    /// quotes may appear right before the closing `"""`/`'''`, so 5 is the max.
    TooManyQuotes,
    /// A backslash followed by a character that isn't a supported escape.
    InvalidEscape(char),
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
    /// The full text being tokenized.
    src: &'a str,
    /// Byte offset of the next unread character.
    pos: usize,
}

impl<'a> Tokenizer<'a> {
    /// Creates a tokenizer positioned at the start of `src`.
    /// A leading UTF-8 byte-order mark (an invisible marker some editors add
    /// to files) is skipped.
    pub fn new(src: &'a str) -> Tokenizer<'a> {
        let mut t = Self { src, pos: 0 };
        // Eat utf-8 BOM
        t.eatc('\u{feff}');
        t
    }

    /// Returns the next token and the span of source text it came from.
    ///
    /// Newlines are not skipped: they end statements in
    /// TOML, so they are returned as [`Token::Newline`].
    ///
    /// Returns `Ok(None)` at the end of the input.
    ///
    /// # Errors
    ///
    /// Returns a [`TokenError`] if the next character cannot start a token,
    /// or if a string is malformed. The error's span says where.
    pub fn next_token(&mut self) -> Result<Option<(Span, Token<'a>)>, TokenError> {
        // remember where this token starts
        let start = self.pos;

        // take one char and decide which token it is
        let token = match self.bump_char() {
            None => return Ok(None),
            Some('[') => Token::LeftBracket,
            Some(']') => Token::RightBracket,
            Some('{') => Token::LeftBrace,
            Some('}') => Token::RightBrace,
            Some('=') => Token::Equals,
            Some(',') => Token::Comma,
            Some(':') => Token::Colon,
            Some('\n') => Token::Newline,
            Some('.') => Token::Period,
            Some('+') => Token::Plus,
            Some(' ' | '\t') => self.whitespace_token(start),
            Some('\'') => {
                // `''` after the first quote means we saw `'''` (multiline)
                if self.eat_str("''") {
                    self.multiline_literal_string(start)?
                } else {
                    self.literal_string(start)?
                }
            }
            Some('"') => {
                if self.eat_str("''") {
                    self.multiline_basic_string(start)?
                } else {
                    self.basic_string(start)?
                }
            }
            Some('#') => {
                self.take_while(is_comment_char);
                Token::Comment(&self.src[start..self.pos])
            }
            Some(c) if is_keylike(c) => {
                self.take_while(is_keylike);
                Token::Keylike(&self.src[start..self.pos])
            }
            Some(c) => {
                return Err(TokenError::new(
                    self.span_from(start),
                    TokenErrorKind::Unexpected(c),
                ));
            }
        };

        // return the token with its span
        Ok(Some((self.span_from(start), token)))
    }

    /// Look at the next char without taking it
    /// Like [`bump_char`](Self::bump_char), reports `\r\n` as `'\n'`.
    fn peek_char(&self) -> Option<char> {
        let rest = &self.src[self.pos..];
        if rest.starts_with("\r\n") {
            return Some('\n');
        }
        rest.chars().next()
    }

    /// Takes the next char. A `\r\n` pair is returned as a single `'\n'`,
    /// so the rest of the tokenizer never sees `\r` before a newline.
    ///
    /// `pos` moves by the char's size in *bytes* (`len_utf8`), because a
    /// char like `é` takes 2 bytes and slicing in the middle would panic.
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

    /// Takes the next char only if it equals `c`. Returns whether it did.
    fn eatc(&mut self, c: char) -> bool {
        if self.peek_char() == Some(c) {
            self.bump_char();
            return true;
        }
        false
    }

    /// Takes the text `s` only if the input starts with it. Returns whether
    /// it did. Used to tell `"` from `"""`.
    fn eat_str(&mut self, s: &str) -> bool {
        if self.src[self.pos..].starts_with(s) {
            self.pos += s.len();
            return true;
        }
        false
    }

    /// Takes chars while `keep` returns `true`, and returns
    /// the text taken. Stops in front of the first char that
    /// doesn't match.
    fn take_while(&mut self, keep: impl Fn(char) -> bool) -> &'a str {
        let start = self.pos;
        while let Some(c) = self.peek_char() {
            if keep(c) {
                self.bump_char();
            } else {
                break;
            }
        }
        &self.src[start..self.pos]
    }

    /// Finishes a whitespace token. The first space/tab was already taken at
    /// `start`; this swallows the rest of the run so `"   "` is one token.
    fn whitespace_token(&mut self, start: usize) -> Token<'a> {
        while self.eatc(' ') || self.eatc('\t') {}
        Token::Whitespace(&self.src[start..self.pos])
    }

    /// Span from `start` up to the current position.
    fn span_from(&self, start: usize) -> Span {
        Span::new(start, self.pos)
    }

    /// Reads a literal string (`'...'`). The opening quote has already been
    /// taken; `start` is its position. No escapes, so the value always
    /// borrows from the source.
    ///
    /// Literal strings are "what you see is what you get": `'C:\path'` keeps
    /// its backslash. The value is the text between the quotes, without them.
    /// A line break before the closing quote is an error.
    fn literal_string(&mut self, start: usize) -> Result<Token<'a>, TokenError> {
        let content_start = self.pos;
        loop {
            match self.peek_char() {
                Some('\'') => {
                    let text = &self.src[content_start..self.pos];
                    self.bump_char();
                    return Ok(Token::String {
                        val: Cow::Borrowed(text),
                        multiline: false,
                    });
                }
                Some('\n') | None => {
                    return Err(TokenError::new(
                        self.span_from(start),
                        TokenErrorKind::UnterminatedString,
                    ));
                }
                Some(_) => {
                    self.bump_char();
                }
            }
        }
    }

    /// Reads a basic string (`"..."`). The opening quote has already been
    /// taken; `start` is its position. Borrows from the source unless an
    /// escape forces a new `String` to be built.
    ///
    /// `owned` stays `None` while the text matches the source exactly (cheap
    /// borrow). At the first backslash we copy everything so far into a
    /// `String`, then append each later char (and each decoded escape) to it.
    fn basic_string(&mut self, start: usize) -> Result<Token<'a>, TokenError> {
        let content_start = self.pos;
        let mut owned: Option<String> = None;
        loop {
            match self.peek_char() {
                Some('"') => {
                    let text = &self.src[content_start..self.pos];
                    self.bump_char();
                    let val = match owned {
                        Some(s) => Cow::Owned(s),
                        None => Cow::Borrowed(text),
                    };
                    return Ok(Token::String {
                        val,
                        multiline: false,
                    });
                }
                Some('\n') | None => {
                    return Err(TokenError::new(
                        self.span_from(start),
                        TokenErrorKind::UnterminatedString,
                    ));
                }
                Some('\\') => {
                    // switch from borrowing to owning, copying what we have so far
                    let buf =
                        owned.get_or_insert_with(|| self.src[content_start..self.pos].to_string());
                    let c = self.read_escape(start)?;
                    buf.push(c);
                }
                Some(c) => {
                    self.bump_char();
                    // only copy chars once we're building an owned String
                    if let Some(buf) = &mut owned {
                        buf.push(c);
                    }
                }
            }
        }
    }

    /// Reads a multiline literal string (`'''...'''`). The opening `'''` has
    /// already been taken; `start` is where it began.
    ///
    /// The returned value is only the content: the surrounding `'''` are
    /// syntax, not part of the text, so they are left out. We want that
    /// because later code wants the string the author meant, not how it was
    /// written, and the token's span still records the original position.
    ///
    /// Following the TOML rules:
    /// - A newline right after the opening `'''` is dropped, so the content
    ///   can start on its own line without a stray blank first line.
    /// - Nothing is escaped, so the value borrows straight from the source.
    /// - One or two `'` may appear inside. If the string ends with extra
    ///   quotes (e.g. `''''` or `'''''`), the last three close the string
    ///   and the extra ones are content. More than 5 in a row is an error.
    fn multiline_literal_string(&mut self, start: usize) -> Result<Token<'a>, TokenError> {
        // eat the leading newline
        self.eatc('\n');
        let content_start = self.pos;
        loop {
            match self.peek_char() {
                None => {
                    return Err(TokenError::new(
                        self.span_from(start),
                        TokenErrorKind::UnterminatedString,
                    ));
                }
                Some('\'') => {
                    let run = self.src[self.pos..]
                        .chars()
                        .take_while(|&c| c == '\'')
                        .count();
                    if run < 3 {
                        self.bump_char();
                        continue;
                    }
                    if run > 5 {
                        return Err(TokenError::new(
                            self.span_from(start),
                            TokenErrorKind::TooManyQuotes,
                        ));
                    }
                    // 3..=5 quotes: the last 3 close the string, any extra
                    // are content
                    let content_end = self.pos + (run - 3);
                    let text = &self.src[content_start..content_end];
                    self.pos += run; // move past every quote in the run
                    return Ok(Token::String {
                        val: Cow::Borrowed(text),
                        multiline: true,
                    });
                }
                Some(_) => {
                    self.bump_char();
                }
            }
        }
    }

    /// Reads a multiline basic string (`"""..."""`). The opening `"""` has
    /// already been taken; `start` is where it began.
    ///
    /// Works like [`multiline_literal_string`](Self::multiline_literal_string)
    /// (quotes removed, first newline dropped, up to 5 quotes in a row), but
    /// escapes like `\t` are decoded. As in [`basic_string`](Self::basic_string),
    /// the value borrows from the source until the first escape, then becomes
    /// an owned `String`.
    ///
    /// Not supported yet: the line-ending backslash and `\u` escapes.
    fn multiline_basic_string(&mut self, start: usize) -> Result<Token<'a>, TokenError> {
        self.eatc('\n');
        let content_start = self.pos;
        let mut owned: Option<String> = None;
        loop {
            match self.peek_char() {
                None => {
                    return Err(TokenError::new(
                        self.span_from(start),
                        TokenErrorKind::UnterminatedString,
                    ));
                }
                Some('\\') => {
                    let buf =
                        owned.get_or_insert_with(|| self.src[content_start..self.pos].to_string());
                    let c = self.read_escape(start)?;
                    buf.push(c);
                }
                Some('"') => {
                    let run = self.src[self.pos..]
                        .chars()
                        .take_while(|&c| c == '"')
                        .count();
                    if run < 3 {
                        self.bump_char();
                        if let Some(buf) = &mut owned {
                            buf.push('"');
                        }
                        continue;
                    }
                    if run > 5 {
                        return Err(TokenError::new(
                            self.span_from(start),
                            TokenErrorKind::TooManyQuotes,
                        ));
                    }
                    // 3..=5 quotes: the last 3 close the string, any extra
                    // are content
                    let content_end = self.pos + (run - 3);
                    let text = &self.src[content_start..content_end];
                    self.pos += run; // move past every quote in the run
                    let val = match owned {
                        Some(mut s) => {
                            s.push_str(&"\"".repeat(run - 3)); // the extra 0–2 content quotes
                            Cow::Owned(s)
                        }
                        None => Cow::Borrowed(text),
                    };
                    return Ok(Token::String {
                        val,
                        multiline: true,
                    });
                }

                Some(c) => {
                    self.bump_char();
                    if let Some(buf) = &mut owned {
                        buf.push(c);
                    }
                }
            }
        }
    }

    /// Reads one escape sequence (like `\n`) and returns the character it
    /// stands for. `self.pos` must be on the backslash;
    /// `start` is the string's opening quote, for the unterminated error.
    ///
    /// Supported: `\n \t \\ \b \f \" \r`. Anything else is
    /// [`TokenErrorKind::InvalidEscape`].
    fn read_escape(&mut self, start: usize) -> Result<char, TokenError> {
        let esc_start = self.pos;
        self.bump_char(); // step over the backslash
        match self.bump_char() {
            Some('n') => Ok('\n'),
            Some('t') => Ok('\t'),
            Some('\\') => Ok('\\'),
            Some('b') => Ok('\u{8}'),
            Some('f') => Ok('\u{c}'),
            Some('"') => Ok('"'),
            Some('r') => Ok('\r'),
            Some(other) => Err(TokenError::new(
                self.span_from(esc_start),
                TokenErrorKind::InvalidEscape(other),
            )),
            None => Err(TokenError::new(
                self.span_from(start),
                TokenErrorKind::UnterminatedString,
            )),
        }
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

/// Characters allowed in a bare key, and in the bare words that become
/// numbers and booleans: ASCII letters, digits, `_` and `-`.
fn is_keylike(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-')
}

/// Once inside a comment, no control characters are allowed
/// except tab
fn is_comment_char(c: char) -> bool {
    match c {
        '\t' => true,
        c if c.is_ascii_control() => false,
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tokenizes the entirety of `src` and returns the tokens without their spans.
    ///
    /// # Panics
    ///
    /// Panics if `src` contains an unexpected character that causes
    /// [`Tokenizer::next_token`] to return an error.
    fn tokens(src: &str) -> Vec<Token<'_>> {
        let mut t = Tokenizer::new(src);
        let mut out = Vec::new();
        while let Some((_span, tok)) = t.next_token().unwrap() {
            out.push(tok);
        }
        out
    }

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

    #[test]
    fn tokens_have_spans() {
        let mut t = Tokenizer::new(" [\r\n");
        assert_eq!(
            t.next_token(),
            Ok(Some((Span::new(0, 1), Token::Whitespace(" "))))
        );
        assert_eq!(
            t.next_token(),
            Ok(Some((Span::new(1, 2), Token::LeftBracket)))
        );
        assert_eq!(t.next_token(), Ok(Some((Span::new(2, 4), Token::Newline))));
    }

    #[test]
    fn punctuation() {
        use Token::*;
        assert_eq!(
            tokens("[]{}=,."),
            vec![
                LeftBracket,
                RightBracket,
                LeftBrace,
                RightBrace,
                Equals,
                Comma,
                Period
            ]
        );
    }

    #[test]
    fn whitespace_runs_become_one_token() {
        use Token::*;
        assert_eq!(
            tokens(" [ \t] "),
            vec![
                Whitespace(" "),
                LeftBracket,
                Whitespace(" \t"),
                RightBracket,
                Whitespace(" "),
            ]
        );
    }

    #[test]
    fn comments_and_newline_are_kept() {
        use Token::*;
        assert_eq!(
            tokens("[ # hi\n]"),
            vec![
                LeftBracket,
                Whitespace(" "),
                Comment("# hi"),
                Newline,
                RightBracket
            ]
        );
    }

    #[test]
    fn unexpected_char_is_an_error() {
        let mut t = Tokenizer::new("[ @");
        assert_eq!(
            t.next_token(),
            Ok(Some((Span::new(0, 1), Token::LeftBracket)))
        );
        assert_eq!(
            t.next_token(),
            Ok(Some((Span::new(1, 2), Token::Whitespace(" "))))
        );
        assert_eq!(
            t.next_token(),
            Err(TokenError {
                span: Span::new(2, 3),
                kind: TokenErrorKind::Unexpected('@'),
            })
        )
    }

    #[test]
    fn error_span_covers_whole_multibyte_char() {
        let mut t = Tokenizer::new("é");
        assert_eq!(
            t.next_token(),
            Err(TokenError {
                span: Span::new(0, 2),
                kind: TokenErrorKind::Unexpected('é'),
            })
        );
    }

    #[test]
    fn take_while_reads_matching_prefix() {
        let mut t = Tokenizer::new("abc_123 = 1");

        let word = t.take_while(|c| c.is_ascii_alphanumeric() || c == '_');

        assert_eq!(word, "abc_123");
        assert_eq!(t.peek_char(), Some(' '));
    }

    #[test]
    fn take_while_edge_cases() {
        // 1. Nothing matches: returns empty string, cursor doesn't move
        // take_while breaks immediately on the first non-matching character
        let mut t = Tokenizer::new("= 123");
        assert_eq!(t.take_while(|c| c.is_ascii_alphanumeric()), "");
        assert_eq!(t.peek_char(), Some('='));

        // 2. Everything matches: consumes to EOF cleanly
        let mut t = Tokenizer::new("hello");
        assert_eq!(t.take_while(|c| c.is_ascii_alphabetic()), "hello");
        assert_eq!(t.peek_char(), None);
    }

    #[test]
    fn bare_words_are_keylike() {
        use Token::*;
        assert_eq!(
            tokens("name = 1"),
            vec![
                Keylike("name"),
                Whitespace(" "),
                Equals,
                Whitespace(" "),
                Keylike("1")
            ]
        );
        assert_eq!(
            tokens("dev-deps true"),
            vec![Keylike("dev-deps"), Whitespace(" "), Keylike("true")]
        );
    }

    #[test]
    fn dots_split_bare_words() {
        use Token::*;
        assert_eq!(tokens("a.b"), vec![Keylike("a"), Period, Keylike("b")]);
    }

    #[test]
    fn tab_inside_comment_allowed() {
        let mut t = Tokenizer::new("#\tx");
        assert_eq!(tokens("#\tx"), vec![Token::Comment("#\tx")]);
        assert_eq!(
            t.next_token(),
            Ok(Some((Span::new(0, 3), Token::Comment("#\tx"))))
        )
    }
}
