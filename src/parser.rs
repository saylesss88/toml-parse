use crate::error::{Error, ErrorKind};
use crate::tokens::{Span, Token, Tokenizer};

struct Parser<'a> {
    src: &'a str,
    tokens: Tokenizer<'a>,
}

impl<'a> Parser<'a> {
    #[must_use]
    pub fn new(src: &'a str) -> Self {
        Self {
            src,
            tokens: Tokenizer::new(src),
        }
    }
    fn next(&mut self) -> Result<Option<(Span, Token<'a>)>, Error> {
        Ok(self.tokens.next_token()?)
    }

    fn peek(&self) -> Result<Option<(Span, Token<'a>)>, Error> {
        Ok(self.tokens.clone().next_token()?)
    }

    fn eat(&mut self, want: &Token<'_>) -> Result<bool, Error> {
        match self.peek()? {
            Some((_, tok)) if tok == *want => {
                self.next()?;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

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
            None => {
                let end = self.src.len();
                Err(Error {
                    span: Span::new(end, end),
                    kind: ErrorKind::Wanted {
                        expected,
                        found: "end of input",
                    },
                })
            }
        }
    }

    // spaces and tabs only
    fn skip_ws(&mut self) -> Result<(), Error> {
        while let Some((_, Token::Whitespace(_))) = self.peek()? {
            self.next()?;
        }
        Ok(())
    }

    // plus newlines and comments
    fn skip_trivia(&mut self) -> Result<(), Error> {
        while let Some((_, Token::Whitespace(_) | Token::Newline | Token::Comment(_))) =
            self.peek()?
        {
            self.next()?;
        }
        Ok(())
    }

    // ws, maybe a comment, then newline or EOF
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
}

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
}
