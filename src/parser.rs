use crate::error::{Error, ErrorKind};
use crate::tokens::{Span, Token, Tokenizer};
use crate::{Table, Value};

/// Recursive-descent parser that consumes [`Token`]s from a [`Tokenizer`]
/// and builds a TOML [`Table`].
struct Parser<'a> {
    /// Original TOML source text, kept for computing end-of-input [`Span`]s.
    src: &'a str,
    /// Underlying token stream.
    tokens: Tokenizer<'a>,
}

impl<'a> Parser<'a> {
    /// Creates a new `Parser` positioned at the start of `src`.
    #[must_use]
    pub fn new(src: &'a str) -> Self {
        Self {
            src,
            tokens: Tokenizer::new(src),
        }
    }

    /// Consumes and returns the next `(Span, Token)` from the tokenizer,
    /// or `Ok(None)` at end of input.
    fn next(&mut self) -> Result<Option<(Span, Token<'a>)>, Error> {
        Ok(self.tokens.next_token()?)
    }

    /// Returns the next `(Span, Token)` without advancing the parser.
    fn peek(&self) -> Result<Option<(Span, Token<'a>)>, Error> {
        Ok(self.tokens.clone().next_token()?)
    }

    /// Consumes the next token if it equals `want`, returning `true` if
    /// consumed or `false` if the stream was left unchanged.
    fn eat(&mut self, want: &Token<'_>) -> Result<bool, Error> {
        match self.peek()? {
            Some((_, tok)) if tok == *want => {
                self.next()?;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    /// Consumes the next token if it equals `want` and returns its [`Span`],
    /// or returns an [`ErrorKind::Wanted`] error describing `expected`.
    fn expect(&mut self, want: &Token<'_>, expected: &'static str) -> Result<Span, Error> {
        match self.next()? {
            Some((span, found)) if found == *want => Ok(span),
            Some((span, found)) => Err(Error {
                span,
                kind: ErrorKind::Wanted {
                    expected,
                    found: describe(&found),
                },
            }),
            None => Err(self.eof_error(expected)),
        }
    }

    /// Skips horizontal whitespace (`spaces` and `tabs`) only.
    fn skip_ws(&mut self) -> Result<(), Error> {
        while let Some((_, Token::Whitespace(_))) = self.peek()? {
            self.next()?;
        }
        Ok(())
    }

    /// Skips whitespace, newlines, and comments.
    fn skip_ws_and_comments(&mut self) -> Result<(), Error> {
        while let Some((_, Token::Whitespace(_) | Token::Newline | Token::Comment(_))) =
            self.peek()?
        {
            self.next()?;
        }
        Ok(())
    }

    /// Consumes trailing horizontal whitespace, an optional comment, and
    /// requires a newline or end of input.
    fn end_of_line(&mut self) -> Result<(), Error> {
        self.skip_ws()?;
        if let Some((_, Token::Comment(_))) = self.peek()? {
            self.next()?;
        }
        match self.next()? {
            Some((_, Token::Newline)) | None => Ok(()),
            Some((span, found)) => Err(Error {
                span,
                kind: ErrorKind::Wanted {
                    expected: "a newline",
                    found: describe(&found),
                },
            }),
        }
    }

    /// Parses a complete TOML document into its root [`Table`].
    fn document(mut self) -> Result<Table, Error> {
        let mut root = Table::new();
        loop {
            self.skip_ws_and_comments()?;
            if self.peek()?.is_none() {
                return Ok(root);
            }
            let (key, value) = self.key_value()?;
            root.insert(key, value);
            self.end_of_line()?;
        }
    }

    /// Parses a single bare or quoted key, rejecting multiline strings.
    fn key(&mut self) -> Result<String, Error> {
        self.skip_ws()?;

        // Layer 1: is there a token at all?
        let Some((span, tok)) = self.next()? else {
            return Err(self.eof_error("a key"));
        };

        // Layer 2: which kind of token is it?
        match tok {
            Token::Keylike(word) => Ok(word.to_string()),
            Token::String { val, multiline } => {
                if multiline {
                    Err(Error {
                        span,
                        kind: ErrorKind::MultilineKey,
                    })
                } else {
                    Ok(val.into_owned())
                }
            }
            other => Err(Error {
                span,
                kind: ErrorKind::Wanted {
                    expected: "a key",
                    found: describe(&other),
                },
            }),
        }
    }

    /// Parses a TOML value. So far: strings and booleans.
    fn value(&mut self) -> Result<Value, Error> {
        let Some((span, tok)) = self.next()? else {
            return Err(self.eof_error("a value"));
        };
        match tok {
            Token::String { val, .. } => Ok(Value::String(val.into_owned())),
            Token::Keylike("true") => Ok(Value::Boolean(true)),
            Token::Keylike("false") => Ok(Value::Boolean(false)),
            other => Err(Error {
                span,
                kind: ErrorKind::Wanted {
                    expected: "a value",
                    found: describe(&other),
                },
            }),
        }
    }

    /// Parses a `key = value` pair.
    fn key_value(&mut self) -> Result<(String, Value), Error> {
        let key = self.key()?;
        self.skip_ws()?;
        self.expect(&Token::Equals, "`=`")?;
        self.skip_ws()?;
        let value = self.value()?;
        Ok((key, value))
    }

    /// Builds an [`ErrorKind::Wanted`] error anchored at the end of `self.src`.
    fn eof_error(&self, expected: &'static str) -> Error {
        let end = self.src.len();
        Error {
            span: Span::new(end, end),
            kind: ErrorKind::Wanted {
                expected,
                found: "end of input",
            },
        }
    }
}

/// Returns a human-readable description of a [`Token`] for error messages.
const fn describe(t: &Token<'_>) -> &'static str {
    match t {
        Token::Newline => "a newline",
        Token::Whitespace(_) => "whitespace",
        Token::Comment(_) => "a comment",
        Token::Keylike(_) => "a word",
        Token::String { .. } => "a string",
        Token::Equals => "`=`",
        _ => "punctuation",
    }
}

/// Parses a TOML document string into a root [`Table`].
///
/// # Errors
///
/// Returns an [`Error`] if `src` contains invalid tokens or violates TOML syntax.
///
/// # Examples
///
/// ```
/// # use toml_parse::parse;
/// let table = parse("name = \"toml-parse\"\n")?;
/// assert!(table.get("name").is_some());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn parse(src: &str) -> Result<crate::Table, Error> {
    Parser::new(src).document()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eat_takes_matching_tokens() {
        let mut p = Parser::new("==");
        assert!(p.eat(&Token::Equals).unwrap());
        assert!(p.eat(&Token::Equals).unwrap());
        assert_eq!(p.peek().unwrap(), None);
    }

    #[test]
    fn parse_flat_document() {
        let t = parse("# config\nname = \"tom\"\n\ndebug = true # inline\n").unwrap();
        assert_eq!(t.get("name"), Some(&Value::String("tom".to_string())));
        assert_eq!(t.get("debug"), Some(&Value::Boolean(true)));
    }

    #[test]
    fn two_pairs_on_one_line_is_an_error() {
        let err = parse("a = true b = false").unwrap_err();
        assert_eq!(err.span, Span::new(9, 10));
        assert_eq!(
            err.kind,
            ErrorKind::Wanted {
                expected: "a newline",
                found: "a word"
            }
        );
    }

    #[test]
    fn missing_equals_is_an_error() {
        let err = parse("a true").unwrap_err();
        assert_eq!(
            err.kind,
            ErrorKind::Wanted {
                expected: "`=`",
                found: "a word"
            }
        );
    }

    #[test]
    fn key_reads_a_bare_word() {
        let mut p = Parser::new("  name = 1");
        assert_eq!(p.key().unwrap(), "name");
    }
}
