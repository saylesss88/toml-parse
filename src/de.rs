use crate::error::Error;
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

    fn eat(&mut self, want: Token<'_>) -> Result<bool, Error> {
        match self.peek()? {
            Some((_, tok)) if tok == want => {
                self.next()?;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    fn expect(&mut self, want: Token<'_>, expected: &'static str) -> Result<Span, Error> {
        todo!()
    }
    // spaces and tabs only
    fn skip_ws(&mut self) -> Result<(), Error> {
        todo!()
    }
    // plus newlines and comments
    fn skip_trivia(&mut self) -> Result<(), Error> {
        todo!()
    }
    // ws, maybe a comment, then newline or EOF
    fn end_of_line(&mut self) -> Result<(), Error> {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eat_takes_matching_tokens() {
        let mut p = Parser::new("==");
        assert!(p.eat(Token::Equals).unwrap());
        assert!(p.eat(Token::Equals).unwrap());
        assert_eq!(p.peek().unwrap(), None);
    }
}
