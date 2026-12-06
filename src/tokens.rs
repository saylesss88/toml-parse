/// A span, designating a range of bytes where a token is located.
#[derive(Eq, PartialEq, Debug, Clone, Copy)]
pub struct Span {
    /// The start of the range.
    pub start: usize,
    /// The end of the range (exclusive).
    pub end: usize,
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
}
