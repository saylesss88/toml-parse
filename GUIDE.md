1. refactor(lexer): make TokenError an enum with a span. Strings are about to add new ways to fail (unterminated, bad escape), and those don't fit found: char. Do this first so the string commits don't also have to change the error type.
2. feat(lexer): emit whitespace and comment tokens. Add the "spans rebuild the input" test. Also, TOML doesn't allow control characters in comments (tab is fine). Right now you accept anything.
3. feat(lexer): add Plus token. You'll need it for +99, +inf and 1e+10. Think about why you need Plus but not Minus.
4. feat(lexer): literal strings ('...'). This is where you meet Cow<'a, str>. Literal strings have no escapes, so they can always borrow from the source.
5. feat(lexer): basic strings with escapes. Hint: only allocate when you hit a backslash. For \uXXXX and \UXXXXXXXX, look at what char::from_u32 returns and why.
6. feat(lexer): multiline strings. Watch for these edge cases:
- A newline right after the opening """ is trimmed.
- A backslash at the end of a line removes the newline and leading whitespace on the next line.
- Up to two quotes can sit right before the closing delimiter, so """""" is legal: an empty string. So is """a""""": the content is a"".

## Phase 2: Value model

7. feat: define Value and Table. You'll have String, Integer(i64), Float(f64), Boolean, Datetime, Array and Table. The real decision is owned (String) or borrowed (Cow<'a, str>). Borrowing ties every Value to the source's lifetime. Try to work out what that costs the user before you pick. For Table, decide whether key order matters to you: BTreeMap sorts the keys, and a Vec of pairs keeps the order they appeared in.

## Phase 3: Parser

8. feat(parser): Parser with one-token lookahead. Hint: your tokenizer is just a &str and a usize. Look at which traits you could derive, and peeking becomes trivial.
9. Keys: bare, quoted and dotted (a."b.c".d).
10. Scalars: booleans, then integers (0x/0o/0b, plus the underscore rules), then floats.
- Floats are where spans pay off. Your lexer turns 3.14 into Keylike("3") Period Keylike("14"). Use the spans to check the three tokens are touching (span.end == next.start) so you reject 3 . 14.
- Also handle inf and nan.
11. key = value lines going into the root table.
12. [table] headers, then [[array.of.tables]].
13. Arrays and inline tables. This is where you get recursion. Arrays can contain newlines and comments. In TOML 1.0, inline tables can't span lines (1.1 relaxes that).
14. Semantic checks. Warn yourself now: this is TOML's actual hard part, harder than the parsing. You need to catch:
- duplicate keys
- a table defined twice
- dotted keys that conflict with [headers]
inline tables extended after they're defined
15. Datetimes. Your lexer turns 1979-05-27T07:32:00Z into keylike/colon fragments, and the spec allows a space instead of the T. Spans and adjacency checks again.
16. Pretty errors. Your unused line_col finally gets a job.

## Phase 4: Conformance

17. Run toml-test. It's the shared test suite real TOML crates use. You write a small binary that decodes TOML and prints the expected JSON, and it throws hundreds of valid and invalid files at it. Watching the failure count drop is very motivating, and it'll find the edge cases you didn't think of.

## Phase 5: Cargo manifests

18. Turn the generic Value into typed structs: TryFrom<&Value> for Manifest. This teaches error enums, TryFrom and the ? operator, all useful Rust you'll keep using.

## Phase 6 (optional): Lossless round-trip

19. If you still want it, store each value's raw text and surrounding whitespace, and write it back out with Display. The goal: run every valid file from toml-test through parse-then-print and get the same text back. Because of step 2, this is an extension rather than a rewrite.

## Small things in the current code

- The comment-skipping code in next_token will move into step 2, so don't polish it.
- There's a typo in a comment: "chare".
- line_col is only used in tests for now, so expect a dead-code warning until step 16.
- A lone \r currently becomes an error that just shows a carriage return as the bad character. Once TokenError is an enum, consider giving it its own clear error, since TOML doesn't allow a bare carriage return.
