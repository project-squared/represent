//! Basic Vim modal editing state machine for the Markdown editor.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VimMode {
    Normal,
    Insert,
}

#[derive(Debug, Clone, Default)]
pub struct VimOutcome {
    pub handled: bool,
    pub modified: bool,
    pub new_cursor: Option<usize>,
    pub surrender_focus: bool,
}

#[derive(Debug, Clone)]
pub struct VimState {
    pub mode: VimMode,
    pending_key: Option<char>,
    yank_buffer: String,
    undo_stack: Vec<(String, usize)>,
}

impl Default for VimState {
    fn default() -> Self {
        Self {
            mode: VimMode::Normal,
            pending_key: None,
            yank_buffer: String::new(),
            undo_stack: Vec::new(),
        }
    }
}

impl VimState {
    pub fn push_undo(&mut self, text: &str, cursor: usize) {
        self.undo_stack.push((text.to_string(), cursor));
        if self.undo_stack.len() > 200 {
            self.undo_stack.remove(0);
        }
    }

    pub fn handle_escape(&mut self) -> VimOutcome {
        self.pending_key = None;
        match self.mode {
            VimMode::Insert => {
                self.mode = VimMode::Normal;
                VimOutcome {
                    handled: true,
                    ..Default::default()
                }
            }
            VimMode::Normal => VimOutcome {
                handled: true,
                surrender_focus: true,
                ..Default::default()
            },
        }
    }

    pub fn handle_normal_char(&mut self, ch: char, text: &mut String, cursor: usize) -> VimOutcome {
        let len = text.chars().count();
        let cursor = cursor.min(len);

        if let Some(pending) = self.pending_key.take() {
            match (pending, ch) {
                ('g', 'g') => {
                    return VimOutcome {
                        handled: true,
                        new_cursor: Some(0),
                        ..Default::default()
                    };
                }
                ('d', 'd') => {
                    self.push_undo(text, cursor);
                    let (start, end, next_cursor) = line_delete_range(text, cursor);
                    self.yank_buffer = drain_char_range(text, start, end);
                    return VimOutcome {
                        handled: true,
                        modified: true,
                        new_cursor: Some(next_cursor.min(text.chars().count())),
                        ..Default::default()
                    };
                }
                ('y', 'y') => {
                    let (start, end, _) = line_delete_range(text, cursor);
                    self.yank_buffer = slice_char_range(text, start, end);
                    return VimOutcome {
                        handled: true,
                        ..Default::default()
                    };
                }
                _ => {}
            }
        }

        match ch {
            'g' | 'd' | 'y' => {
                self.pending_key = Some(ch);
                VimOutcome {
                    handled: true,
                    ..Default::default()
                }
            }
            'h' => VimOutcome {
                handled: true,
                new_cursor: Some(move_left_on_line(text, cursor)),
                ..Default::default()
            },
            'l' => VimOutcome {
                handled: true,
                new_cursor: Some(move_right_on_line(text, cursor)),
                ..Default::default()
            },
            'j' => VimOutcome {
                handled: true,
                new_cursor: Some(move_vertical(text, cursor, 1)),
                ..Default::default()
            },
            'k' => VimOutcome {
                handled: true,
                new_cursor: Some(move_vertical(text, cursor, -1)),
                ..Default::default()
            },
            '0' => VimOutcome {
                handled: true,
                new_cursor: Some(line_start(text, cursor)),
                ..Default::default()
            },
            '$' => VimOutcome {
                handled: true,
                new_cursor: Some(line_end(text, cursor)),
                ..Default::default()
            },
            'G' => VimOutcome {
                handled: true,
                new_cursor: Some(last_line_start(text)),
                ..Default::default()
            },
            'w' => VimOutcome {
                handled: true,
                new_cursor: Some(next_word_start(text, cursor)),
                ..Default::default()
            },
            'b' => VimOutcome {
                handled: true,
                new_cursor: Some(prev_word_start(text, cursor)),
                ..Default::default()
            },
            'e' => VimOutcome {
                handled: true,
                new_cursor: Some(word_end(text, cursor)),
                ..Default::default()
            },
            'i' => {
                self.push_undo(text, cursor);
                self.mode = VimMode::Insert;
                VimOutcome {
                    handled: true,
                    ..Default::default()
                }
            }
            'I' => {
                self.push_undo(text, cursor);
                self.mode = VimMode::Insert;
                VimOutcome {
                    handled: true,
                    new_cursor: Some(line_start(text, cursor)),
                    ..Default::default()
                }
            }
            'a' => {
                self.push_undo(text, cursor);
                self.mode = VimMode::Insert;
                let next = if cursor < len && nth_char(text, cursor) != Some('\n') {
                    cursor + 1
                } else {
                    cursor
                };
                VimOutcome {
                    handled: true,
                    new_cursor: Some(next),
                    ..Default::default()
                }
            }
            'A' => {
                self.push_undo(text, cursor);
                self.mode = VimMode::Insert;
                VimOutcome {
                    handled: true,
                    new_cursor: Some(line_end(text, cursor)),
                    ..Default::default()
                }
            }
            'o' => {
                self.push_undo(text, cursor);
                self.mode = VimMode::Insert;
                let end = line_end(text, cursor);
                insert_char_at(text, end, '\n');
                VimOutcome {
                    handled: true,
                    modified: true,
                    new_cursor: Some(end + 1),
                    ..Default::default()
                }
            }
            'O' => {
                self.push_undo(text, cursor);
                self.mode = VimMode::Insert;
                let start = line_start(text, cursor);
                insert_char_at(text, start, '\n');
                VimOutcome {
                    handled: true,
                    modified: true,
                    new_cursor: Some(start),
                    ..Default::default()
                }
            }
            'x' => {
                if cursor < len && nth_char(text, cursor) != Some('\n') {
                    self.push_undo(text, cursor);
                    drain_char_range(text, cursor, cursor + 1);
                    VimOutcome {
                        handled: true,
                        modified: true,
                        new_cursor: Some(cursor.min(text.chars().count())),
                        ..Default::default()
                    }
                } else {
                    VimOutcome {
                        handled: true,
                        ..Default::default()
                    }
                }
            }
            'p' => {
                if self.yank_buffer.is_empty() {
                    return VimOutcome {
                        handled: true,
                        ..Default::default()
                    };
                }
                self.push_undo(text, cursor);
                let paste_pos = if self.yank_buffer.ends_with('\n') {
                    let end = line_end(text, cursor);
                    if end < text.chars().count() {
                        end + 1
                    } else {
                        insert_char_at(text, end, '\n');
                        end + 1
                    }
                } else if cursor < len && nth_char(text, cursor) != Some('\n') {
                    cursor + 1
                } else {
                    cursor
                };
                insert_str_at(text, paste_pos, &self.yank_buffer);
                VimOutcome {
                    handled: true,
                    modified: true,
                    new_cursor: Some(paste_pos),
                    ..Default::default()
                }
            }
            'u' => {
                if let Some((prev_text, prev_cursor)) = self.undo_stack.pop() {
                    *text = prev_text;
                    VimOutcome {
                        handled: true,
                        modified: true,
                        new_cursor: Some(prev_cursor.min(text.chars().count())),
                        ..Default::default()
                    }
                } else {
                    VimOutcome {
                        handled: true,
                        ..Default::default()
                    }
                }
            }
            _ => VimOutcome {
                handled: true,
                ..Default::default()
            },
        }
    }
}

fn char_to_byte(text: &str, char_idx: usize) -> usize {
    text.char_indices()
        .nth(char_idx)
        .map(|(b, _)| b)
        .unwrap_or(text.len())
}

fn nth_char(text: &str, char_idx: usize) -> Option<char> {
    text.chars().nth(char_idx)
}

fn slice_char_range(text: &str, start: usize, end: usize) -> String {
    let b_start = char_to_byte(text, start);
    let b_end = char_to_byte(text, end);
    text[b_start..b_end].to_string()
}

fn drain_char_range(text: &mut String, start: usize, end: usize) -> String {
    let b_start = char_to_byte(text, start);
    let b_end = char_to_byte(text, end);
    text.drain(b_start..b_end).collect()
}

fn insert_char_at(text: &mut String, char_idx: usize, ch: char) {
    let b = char_to_byte(text, char_idx);
    text.insert(b, ch);
}

fn insert_str_at(text: &mut String, char_idx: usize, s: &str) {
    let b = char_to_byte(text, char_idx);
    text.insert_str(b, s);
}

fn line_start(text: &str, cursor: usize) -> usize {
    let chars: Vec<char> = text.chars().collect();
    let mut i = cursor.min(chars.len());
    while i > 0 && chars[i - 1] != '\n' {
        i -= 1;
    }
    i
}

fn line_end(text: &str, cursor: usize) -> usize {
    let chars: Vec<char> = text.chars().collect();
    let mut i = cursor.min(chars.len());
    while i < chars.len() && chars[i] != '\n' {
        i += 1;
    }
    i
}

fn last_line_start(text: &str) -> usize {
    line_start(text, text.chars().count())
}

fn move_left_on_line(text: &str, cursor: usize) -> usize {
    let start = line_start(text, cursor);
    if cursor > start {
        cursor - 1
    } else {
        cursor
    }
}

fn move_right_on_line(text: &str, cursor: usize) -> usize {
    let end = line_end(text, cursor);
    if cursor < end {
        cursor + 1
    } else {
        cursor
    }
}

fn move_vertical(text: &str, cursor: usize, delta: isize) -> usize {
    let chars: Vec<char> = text.chars().collect();
    let cur_start = line_start(text, cursor);
    let col = cursor - cur_start;

    if delta > 0 {
        let cur_end = line_end(text, cursor);
        if cur_end >= chars.len() {
            return cursor;
        }
        let next_start = cur_end + 1;
        let next_end = line_end(text, next_start);
        (next_start + col).min(next_end)
    } else {
        if cur_start == 0 {
            return cursor;
        }
        let prev_end = cur_start - 1;
        let prev_start = line_start(text, prev_end);
        (prev_start + col).min(prev_end)
    }
}

fn line_delete_range(text: &str, cursor: usize) -> (usize, usize, usize) {
    let chars: Vec<char> = text.chars().collect();
    let start = line_start(text, cursor);
    let end = line_end(text, cursor);
    if end < chars.len() {
        (start, end + 1, start)
    } else if start > 0 {
        // Last line without trailing newline: also remove preceding newline
        (start - 1, end, line_start(text, start - 1))
    } else {
        (start, end, 0)
    }
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn next_word_start(text: &str, cursor: usize) -> usize {
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();
    let mut i = cursor.min(len);
    if i >= len {
        return len;
    }
    if is_word_char(chars[i]) {
        while i < len && is_word_char(chars[i]) {
            i += 1;
        }
    } else if !chars[i].is_whitespace() {
        while i < len && !is_word_char(chars[i]) && !chars[i].is_whitespace() {
            i += 1;
        }
    }
    while i < len && chars[i].is_whitespace() {
        i += 1;
    }
    i
}

fn prev_word_start(text: &str, cursor: usize) -> usize {
    let chars: Vec<char> = text.chars().collect();
    let mut i = cursor.min(chars.len());
    if i == 0 {
        return 0;
    }
    i -= 1;
    while i > 0 && chars[i].is_whitespace() {
        i -= 1;
    }
    if is_word_char(chars[i]) {
        while i > 0 && is_word_char(chars[i - 1]) {
            i -= 1;
        }
    } else if !chars[i].is_whitespace() {
        while i > 0 && !is_word_char(chars[i - 1]) && !chars[i - 1].is_whitespace() {
            i -= 1;
        }
    }
    i
}

fn word_end(text: &str, cursor: usize) -> usize {
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();
    if len == 0 {
        return 0;
    }
    let mut i = (cursor + 1).min(len - 1);
    while i < len - 1 && chars[i].is_whitespace() {
        i += 1;
    }
    if is_word_char(chars[i]) {
        while i + 1 < len && is_word_char(chars[i + 1]) {
            i += 1;
        }
    } else if !chars[i].is_whitespace() {
        while i + 1 < len && !is_word_char(chars[i + 1]) && !chars[i + 1].is_whitespace() {
            i += 1;
        }
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn motions_and_line_navigation() {
        let mut vim = VimState::default();
        let mut text = "hello world\nsecond line\nthird".to_string();

        // j moves down preserving column
        let out = vim.handle_normal_char('j', &mut text, 2);
        assert_eq!(out.new_cursor, Some(14)); // 'c' in "second"

        // k moves up
        let out = vim.handle_normal_char('k', &mut text, 14);
        assert_eq!(out.new_cursor, Some(2));

        // $ and 0
        assert_eq!(vim.handle_normal_char('$', &mut text, 2).new_cursor, Some(11));
        assert_eq!(vim.handle_normal_char('0', &mut text, 8).new_cursor, Some(0));

        // G and gg
        assert_eq!(vim.handle_normal_char('G', &mut text, 0).new_cursor, Some(24));
        vim.handle_normal_char('g', &mut text, 24);
        assert_eq!(vim.handle_normal_char('g', &mut text, 24).new_cursor, Some(0));
    }

    #[test]
    fn word_motions() {
        let mut vim = VimState::default();
        let mut text = "alpha beta gamma".to_string();

        assert_eq!(vim.handle_normal_char('w', &mut text, 0).new_cursor, Some(6));
        assert_eq!(vim.handle_normal_char('e', &mut text, 6).new_cursor, Some(9));
        assert_eq!(vim.handle_normal_char('b', &mut text, 9).new_cursor, Some(6));
    }

    #[test]
    fn edit_yank_paste_and_undo() {
        let mut vim = VimState::default();
        let mut text = "one\ntwo\nthree".to_string();

        // dd deletes first line
        vim.handle_normal_char('d', &mut text, 0);
        let out = vim.handle_normal_char('d', &mut text, 0);
        assert!(out.modified);
        assert_eq!(text, "two\nthree");

        // p pastes below current line
        let out = vim.handle_normal_char('p', &mut text, 0);
        assert!(out.modified);
        assert_eq!(text, "two\none\nthree");

        // u undoes paste
        let out = vim.handle_normal_char('u', &mut text, 0);
        assert!(out.modified);
        assert_eq!(text, "two\nthree");

        // u undoes dd
        let out = vim.handle_normal_char('u', &mut text, 0);
        assert!(out.modified);
        assert_eq!(text, "one\ntwo\nthree");
    }

    #[test]
    fn insert_transitions_and_escape() {
        let mut vim = VimState::default();
        let mut text = "hello".to_string();

        assert_eq!(vim.mode, VimMode::Normal);
        vim.handle_normal_char('a', &mut text, 0);
        assert_eq!(vim.mode, VimMode::Insert);

        let esc1 = vim.handle_escape();
        assert_eq!(vim.mode, VimMode::Normal);
        assert!(!esc1.surrender_focus);

        let esc2 = vim.handle_escape();
        assert!(esc2.surrender_focus);
    }
}
