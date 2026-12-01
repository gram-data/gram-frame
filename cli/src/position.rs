//! Positions in a source text. The library reports UTF-8 byte offsets; the command line prints characters and
//! JSON carries UTF-16 code units, as `gram lint` does (ADR-006 2.2).

/// A position found from a byte offset.
pub struct Pos {
    /// The line, from 0.
    pub line: usize,
    /// Unicode characters from the start of the line, from 0.
    pub chars: usize,
    /// UTF-16 code units from the start of the line, from 0.
    pub utf16: usize,
}

/// The line starts of a text, to find positions.
pub struct LineIndex<'a> {
    src: &'a str,
    starts: Vec<usize>,
}

impl<'a> LineIndex<'a> {
    pub fn new(src: &'a str) -> Self {
        let mut starts = vec![0];
        starts.extend(src.match_indices('\n').map(|(i, _)| i + 1));
        LineIndex { src, starts }
    }

    pub fn locate(&self, offset: usize) -> Pos {
        let mut at = offset.min(self.src.len());
        while !self.src.is_char_boundary(at) {
            at -= 1;
        }
        let line = self.starts.partition_point(|&s| s <= at) - 1;
        let before = &self.src[self.starts[line]..at];
        Pos { line, chars: before.chars().count(), utf16: before.encode_utf16().count() }
    }
}
