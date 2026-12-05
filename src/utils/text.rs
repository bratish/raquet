/// Editing positions count Unicode scalar values, not UTF-8 bytes.
/// A position past the last character maps to the end of the string.
///
/// ```
/// use raquet::utils::text::byte_index;
///
/// let text = "café!";
/// assert_eq!(&text[byte_index(text, 4)..], "!");
/// assert_eq!(byte_index(text, 10), text.len());
/// ```
pub fn byte_index(text: &str, position: usize) -> usize {
    text.char_indices()
        .nth(position)
        .map_or(text.len(), |(index, _)| index)
}

pub fn slice(text: &str, start: usize, end: usize) -> &str {
    &text[byte_index(text, start)..byte_index(text, end)]
}

pub trait TextEdit {
    fn insert_char(&mut self, position: usize, ch: char);
    fn insert_text(&mut self, position: usize, text: &str);
    fn remove_char(&mut self, position: usize);
    fn replace_chars(&mut self, start: usize, end: usize, text: &str);
}

impl TextEdit for String {
    fn insert_char(&mut self, position: usize, ch: char) {
        self.insert(byte_index(self, position), ch);
    }
    fn insert_text(&mut self, position: usize, text: &str) {
        self.insert_str(byte_index(self, position), text);
    }
    fn remove_char(&mut self, position: usize) {
        let byte = byte_index(self, position);
        if byte < self.len() {
            self.remove(byte);
        }
    }
    fn replace_chars(&mut self, start: usize, end: usize, text: &str) {
        self.replace_range(byte_index(self, start)..byte_index(self, end), text);
    }
}
