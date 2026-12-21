//! UTF-8 safe single-line text input with cursor, selection, and clipboard editing.

#[derive(Clone, Debug, Default)]
pub struct TextInput {
    pub text: String,
    pub cursor: usize,
    pub anchor: Option<usize>,
}

impl TextInput {
    pub fn selection(&self) -> Option<(usize, usize)> {
        let a = self.anchor?;
        if a == self.cursor {
            None
        } else if a < self.cursor {
            Some((a, self.cursor))
        } else {
            Some((self.cursor, a))
        }
    }

    pub fn select_all(&mut self) {
        if self.text.is_empty() {
            self.cursor = 0;
            self.anchor = None;
        } else {
            self.anchor = Some(0);
            self.cursor = self.text.len();
        }
    }

    pub fn delete_selection(&mut self) -> bool {
        if let Some((s, e)) = self.selection() {
            self.text.replace_range(s..e, "");
            self.cursor = s;
            self.anchor = None;
            true
        } else {
            false
        }
    }

    pub fn insert_str(&mut self, s: &str) {
        self.delete_selection();
        self.text.insert_str(self.cursor, s);
        self.cursor += s.len();
        self.anchor = None;
    }

    pub fn backspace(&mut self) {
        if self.delete_selection() || self.cursor == 0 {
            return;
        }
        let prev = prev_char(&self.text, self.cursor);
        self.text.replace_range(prev..self.cursor, "");
        self.cursor = prev;
    }

    pub fn delete_forward(&mut self) {
        if self.delete_selection() || self.cursor >= self.text.len() {
            return;
        }
        let next = next_char(&self.text, self.cursor);
        self.text.replace_range(self.cursor..next, "");
    }

    pub fn delete_word_backward(&mut self) {
        if self.delete_selection() || self.cursor == 0 {
            return;
        }
        let mut p = self.cursor;
        while p > 0 {
            let prev = prev_char(&self.text, p);
            if !self.text[prev..p].chars().all(|c| c.is_whitespace()) {
                break;
            }
            p = prev;
        }
        while p > 0 {
            let prev = prev_char(&self.text, p);
            if self.text[prev..p].chars().all(|c| c.is_whitespace()) {
                break;
            }
            p = prev;
        }
        self.text.replace_range(p..self.cursor, "");
        self.cursor = p;
    }

    pub fn move_left(&mut self, shift: bool) {
        if !shift {
            if let Some((s, _)) = self.selection() {
                self.cursor = s;
                self.anchor = None;
                return;
            }
            self.anchor = None;
        } else if self.anchor.is_none() {
            self.anchor = Some(self.cursor);
        }
        self.cursor = prev_char(&self.text, self.cursor);
    }

    pub fn move_right(&mut self, shift: bool) {
        if !shift {
            if let Some((_, e)) = self.selection() {
                self.cursor = e;
                self.anchor = None;
                return;
            }
            self.anchor = None;
        } else if self.anchor.is_none() {
            self.anchor = Some(self.cursor);
        }
        self.cursor = next_char(&self.text, self.cursor);
    }

    pub fn move_home(&mut self, shift: bool) {
        if shift && self.anchor.is_none() {
            self.anchor = Some(self.cursor);
        } else if !shift {
            self.anchor = None;
        }
        self.cursor = 0;
    }

    pub fn move_end(&mut self, shift: bool) {
        if shift && self.anchor.is_none() {
            self.anchor = Some(self.cursor);
        } else if !shift {
            self.anchor = None;
        }
        self.cursor = self.text.len();
    }
}

fn prev_char(s: &str, idx: usize) -> usize {
    let mut i = idx.saturating_sub(1);
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

fn next_char(s: &str, idx: usize) -> usize {
    let mut i = (idx + 1).min(s.len());
    while i < s.len() && !s.is_char_boundary(i) {
        i += 1;
    }
    i
}
