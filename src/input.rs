//! Single-line text field with a movable cursor (dialogs).

/// Value + cursor position on char boundaries (multibyte-safe).
#[derive(Default)]
pub struct TextField {
    value: String,
    cursor: usize,
}

impl TextField {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    /// Value before and after the cursor (the caret renders between them).
    pub fn split_at_cursor(&self) -> (&str, &str) {
        (&self.value[..self.cursor], &self.value[self.cursor..])
    }

    pub fn clear(&mut self) {
        self.value.clear();
        self.cursor = 0;
    }

    /// Replace content, cursor to the end.
    pub fn set(&mut self, text: &str) {
        self.value = text.to_string();
        self.cursor = self.value.len();
    }

    /// Insert a char at the cursor.
    pub fn insert(&mut self, c: char) {
        self.value.insert(self.cursor, c);
        self.cursor += c.len_utf8();
    }

    /// Delete the char before the cursor.
    pub fn backspace(&mut self) {
        let Some(start) = self.prev_boundary() else {
            return;
        };
        self.value.replace_range(start..self.cursor, "");
        self.cursor = start;
    }

    /// Delete the char at the cursor.
    pub fn delete(&mut self) {
        let Some(end) = self.next_boundary() else {
            return;
        };
        self.value.replace_range(self.cursor..end, "");
    }

    pub fn left(&mut self) {
        if let Some(i) = self.prev_boundary() {
            self.cursor = i;
        }
    }

    pub fn right(&mut self) {
        if let Some(i) = self.next_boundary() {
            self.cursor = i;
        }
    }

    pub fn home(&mut self) {
        self.cursor = 0;
    }

    pub fn end(&mut self) {
        self.cursor = self.value.len();
    }

    fn prev_boundary(&self) -> Option<usize> {
        self.value[..self.cursor]
            .char_indices()
            .next_back()
            .map(|(i, _)| i)
    }

    fn next_boundary(&self) -> Option<usize> {
        self.value[self.cursor..]
            .chars()
            .next()
            .map(|c| self.cursor + c.len_utf8())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_moves_cursor() {
        let mut f = TextField::new();
        for c in "abc".chars() {
            f.insert(c);
        }
        assert_eq!(f.value(), "abc");
        assert_eq!(f.split_at_cursor(), ("abc", ""));
        f.left();
        f.left();
        f.insert('X'); // multibyte char into the middle
        assert_eq!(f.value(), "aXbc");
        assert_eq!(f.split_at_cursor(), ("aX", "bc"));
    }

    #[test]
    fn backspace_and_delete() {
        let mut f = TextField::new();
        f.set("art");
        f.end();
        f.backspace();
        assert_eq!(f.value(), "ar");
        f.left();
        f.delete(); // removes 'r'
        assert_eq!(f.value(), "a");
        // Boundaries are safe: backspace at home, delete at end.
        f.home();
        f.backspace();
        assert_eq!(f.value(), "a");
        f.end();
        f.delete();
        assert_eq!(f.value(), "a");
        // Empty field: both are no-ops.
        f.clear();
        f.backspace();
        f.delete();
        assert_eq!(f.value(), "");
    }

    #[test]
    fn navigation_bounds() {
        let mut f = TextField::new();
        f.set("test");
        f.home();
        assert_eq!(f.split_at_cursor(), ("", "test"));
        f.left(); // cannot go past the start
        assert_eq!(f.split_at_cursor(), ("", "test"));
        f.end();
        f.right(); // cannot go past the end
        assert_eq!(f.split_at_cursor(), ("test", ""));
    }
}
