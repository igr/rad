//! Conversion between LSP positions and Rust byte offsets.
//!
//! LSP counts `character` in the negotiated encoding (UTF-16 by default).
//! Never use a protocol character offset as a byte offset.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PositionEncoding {
    Utf8,
    #[default]
    Utf16,
    Utf32,
}

impl PositionEncoding {
    pub fn from_lsp(kind: Option<&lsp_types::PositionEncodingKind>) -> Self {
        match kind.map(|k| k.as_str()) {
            Some("utf-8") => Self::Utf8,
            Some("utf-32") => Self::Utf32,
            _ => Self::Utf16,
        }
    }

    fn units(self, c: char) -> usize {
        match self {
            Self::Utf8 => c.len_utf8(),
            Self::Utf16 => c.len_utf16(),
            Self::Utf32 => 1,
        }
    }
}

/// Byte offsets of line starts. Recognizes `\n`, `\r\n` and lone `\r` terminators.
#[derive(Clone, Debug)]
pub struct LineIndex {
    starts: Vec<usize>,
    len: usize,
}

impl LineIndex {
    pub fn new(text: &str) -> Self {
        let bytes = text.as_bytes();
        let mut starts = vec![0];
        let mut i = 0;
        while i < bytes.len() {
            match bytes[i] {
                b'\n' => starts.push(i + 1),
                b'\r' => {
                    if bytes.get(i + 1) == Some(&b'\n') {
                        i += 1;
                    }
                    starts.push(i + 1);
                }
                _ => {}
            }
            i += 1;
        }
        Self {
            starts,
            len: text.len(),
        }
    }

    pub fn line_count(&self) -> usize {
        self.starts.len()
    }

    /// Byte range of `line` without its terminator.
    pub fn line_range(&self, text: &str, line: usize) -> std::ops::Range<usize> {
        let start = self.starts[line.min(self.starts.len() - 1)];
        let mut end = self.starts.get(line + 1).copied().unwrap_or(self.len);
        let bytes = text.as_bytes();
        if end > start && bytes.get(end - 1) == Some(&b'\n') {
            end -= 1;
        }
        if end > start && bytes.get(end - 1) == Some(&b'\r') {
            end -= 1;
        }
        start..end
    }

    /// Converts an LSP position to a byte offset, clamping past-the-end values.
    pub fn offset(&self, text: &str, line: u32, character: u32, enc: PositionEncoding) -> usize {
        let line = line as usize;
        if line >= self.starts.len() {
            return self.len;
        }
        let range = self.line_range(text, line);
        let mut remaining = character as usize;
        for (ix, c) in text[range.clone()].char_indices() {
            let units = enc.units(c);
            if remaining < units {
                // Inside a multi-unit character: snap to its start.
                return range.start + ix;
            }
            remaining -= units;
            if remaining == 0 {
                return range.start + ix + c.len_utf8();
            }
        }
        range.end
    }

    /// Converts a byte offset to an LSP (line, character) pair.
    pub fn position(&self, text: &str, offset: usize, enc: PositionEncoding) -> (u32, u32) {
        let mut offset = offset.min(self.len);
        while !text.is_char_boundary(offset) {
            offset -= 1;
        }
        let line = match self.starts.binary_search(&offset) {
            Ok(l) => l,
            Err(l) => l - 1,
        };
        let range = self.line_range(text, line);
        let end = offset.min(range.end);
        let character: usize = text[range.start..end].chars().map(|c| enc.units(c)).sum();
        (line as u32, character as u32)
    }

    pub fn lsp_position(
        &self,
        text: &str,
        offset: usize,
        enc: PositionEncoding,
    ) -> lsp_types::Position {
        let (line, character) = self.position(text, offset, enc);
        lsp_types::Position { line, character }
    }

    pub fn lsp_offset(&self, text: &str, pos: lsp_types::Position, enc: PositionEncoding) -> usize {
        self.offset(text, pos.line, pos.character, enc)
    }

    /// Zero-based line containing `offset`.
    pub fn line_of(&self, offset: usize) -> usize {
        match self.starts.binary_search(&offset.min(self.len)) {
            Ok(l) => l,
            Err(l) => l - 1,
        }
    }

    pub fn line_start(&self, line: usize) -> usize {
        self.starts[line.min(self.starts.len() - 1)]
    }
}

#[cfg(test)]
mod tests {
    use super::PositionEncoding::*;
    use super::*;

    #[test]
    fn ascii_round_trip() {
        let text = "class A {\n  int x;\n}\n";
        let idx = LineIndex::new(text);
        assert_eq!(idx.line_count(), 4);
        let off = idx.offset(text, 1, 6, Utf16);
        assert_eq!(&text[off..off + 1], "x");
        assert_eq!(idx.position(text, off, Utf16), (1, 6));
    }

    #[test]
    fn emoji_before_symbol_uses_two_utf16_units() {
        let text = "String s = \"🚀\"; int target = compute();";
        let idx = LineIndex::new(text);
        let byte = text.find("target").unwrap();
        // "String s = \"" is 12 chars, the emoji is 2 UTF-16 units, then "\"; int " is 7.
        assert_eq!(idx.position(text, byte, Utf16), (0, 21));
        assert_eq!(idx.position(text, byte, Utf32), (0, 20));
        assert_eq!(idx.position(text, byte, Utf8), (0, byte as u32));
        assert_eq!(idx.offset(text, 0, 21, Utf16), byte);
        assert_eq!(idx.offset(text, 0, 20, Utf32), byte);
        // Pointing into the middle of the surrogate pair snaps to the emoji start.
        let emoji = text.find('🚀').unwrap();
        assert_eq!(idx.offset(text, 0, 13, Utf16), emoji);
    }

    #[test]
    fn multibyte_utf8_text() {
        let text = "héllo 世界 x";
        let idx = LineIndex::new(text);
        let byte = text.find('x').unwrap();
        assert_eq!(idx.position(text, byte, Utf16), (0, 9));
        assert_eq!(idx.offset(text, 0, 9, Utf16), byte);
        // An offset inside a multibyte character is moved to its start.
        let inside = text.find('世').unwrap() + 1;
        assert_eq!(idx.position(text, inside, Utf16), (0, 6));
    }

    #[test]
    fn crlf_and_lone_cr_terminators() {
        let text = "a\r\nbb\rccc\n\nd";
        let idx = LineIndex::new(text);
        assert_eq!(idx.line_count(), 5);
        assert_eq!(idx.line_range(text, 0), 0..1);
        assert_eq!(&text[idx.line_range(text, 1)], "bb");
        assert_eq!(&text[idx.line_range(text, 2)], "ccc");
        assert_eq!(idx.line_range(text, 3), 10..10);
        assert_eq!(idx.offset(text, 2, 1, Utf16), text.find("cc").unwrap() + 1);
        let d = text.find('d').unwrap();
        assert_eq!(idx.position(text, d, Utf16), (4, 0));
        // A position on the terminator itself maps to the line end.
        assert_eq!(idx.position(text, 2, Utf16), (0, 1));
    }

    #[test]
    fn clamps_out_of_range_positions() {
        let text = "ab\ncd";
        let idx = LineIndex::new(text);
        assert_eq!(idx.offset(text, 0, 99, Utf16), 2);
        assert_eq!(idx.offset(text, 7, 0, Utf16), text.len());
        assert_eq!(idx.position(text, 999, Utf16), (1, 2));
        let empty = LineIndex::new("");
        assert_eq!(empty.offset("", 0, 5, Utf16), 0);
        assert_eq!(empty.position("", 0, Utf16), (0, 0));
    }

    #[test]
    fn trailing_newline_creates_empty_last_line() {
        let text = "x\n";
        let idx = LineIndex::new(text);
        assert_eq!(idx.line_count(), 2);
        assert_eq!(idx.position(text, 2, Utf16), (1, 0));
        assert_eq!(idx.line_of(2), 1);
        assert_eq!(idx.line_start(1), 2);
    }
}
