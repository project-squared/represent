//! Basic Vim modal editing state machine for the Markdown editor.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VimMode {
    Normal,
    Insert,
    Visual,
    VisualLine,
    VisualBlock,
}

impl VimMode {
    pub fn is_visual(self) -> bool {
        matches!(self, Self::Visual | Self::VisualLine | Self::VisualBlock)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum YankKind {
    #[default]
    Charwise,
    Linewise,
    Blockwise,
}

#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub struct VimOutcome {
    pub handled: bool,
    pub modified: bool,
    pub new_cursor: Option<usize>,
    pub surrender_focus: bool,
    pub clipboard_text: Option<String>,
}

#[derive(Debug, Clone)]
pub struct VimState {
    pub mode: VimMode,
    pending_key: Option<char>,
    yank_buffer: String,
    yank_kind: YankKind,
    visual_anchor: Option<usize>,
    undo_stack: Vec<(String, usize)>,
}

impl Default for VimState {
    fn default() -> Self {
        Self {
            mode: VimMode::Normal,
            pending_key: None,
            yank_buffer: String::new(),
            yank_kind: YankKind::Charwise,
            visual_anchor: None,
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
            VimMode::Visual | VimMode::VisualLine | VimMode::VisualBlock => {
                self.mode = VimMode::Normal;
                self.visual_anchor = None;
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

    pub fn handle_ctrl_v(&mut self, cursor: usize) -> VimOutcome {
        self.pending_key = None;
        if self.mode == VimMode::VisualBlock {
            self.mode = VimMode::Normal;
            self.visual_anchor = None;
        } else {
            if !self.mode.is_visual() {
                self.visual_anchor = Some(cursor);
            }
            self.mode = VimMode::VisualBlock;
        }
        VimOutcome {
            handled: true,
            ..Default::default()
        }
    }

    pub fn visual_ranges(&self, text: &str, cursor: usize) -> Vec<(usize, usize)> {
        let Some(anchor) = self.visual_anchor else {
            return Vec::new();
        };
        let len = text.chars().count();
        let anchor = anchor.min(len);
        let cursor = cursor.min(len);

        match self.mode {
            VimMode::Visual => {
                let (lo, hi) = if anchor <= cursor {
                    (anchor, cursor)
                } else {
                    (cursor, anchor)
                };
                let end = (hi + 1).min(len);
                if lo < end {
                    vec![(lo, end)]
                } else {
                    Vec::new()
                }
            }
            VimMode::VisualLine => {
                let (lo, hi) = if anchor <= cursor {
                    (anchor, cursor)
                } else {
                    (cursor, anchor)
                };
                let start = line_start(text, lo);
                let mut end = line_end(text, hi);
                if end < len && nth_char(text, end) == Some('\n') {
                    end += 1;
                }
                if start < end {
                    vec![(start, end)]
                } else {
                    Vec::new()
                }
            }
            VimMode::VisualBlock => {
                let (a_line, a_col) = line_and_col(text, anchor);
                let (c_line, c_col) = line_and_col(text, cursor);
                let (top_line, bot_line) = if a_line <= c_line {
                    (a_line, c_line)
                } else {
                    (c_line, a_line)
                };
                let (left_col, right_col) = if a_col <= c_col {
                    (a_col, c_col)
                } else {
                    (c_col, a_col)
                };

                let mut ranges = Vec::new();
                for line_idx in top_line..=bot_line {
                    let ls = nth_line_start(text, line_idx);
                    let le = line_end(text, ls);
                    let line_len = le - ls;
                    if left_col < line_len {
                        let start = ls + left_col;
                        let end = (ls + right_col + 1).min(le);
                        if start < end {
                            ranges.push((start, end));
                        }
                    }
                }
                ranges
            }
            _ => Vec::new(),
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
                    self.yank_kind = YankKind::Linewise;
                    return VimOutcome {
                        handled: true,
                        modified: true,
                        new_cursor: Some(next_cursor.min(text.chars().count())),
                        clipboard_text: Some(self.yank_buffer.clone()),
                        ..Default::default()
                    };
                }
                ('y', 'y') => {
                    let (start, end, _) = line_delete_range(text, cursor);
                    self.yank_buffer = slice_char_range(text, start, end);
                    self.yank_kind = YankKind::Linewise;
                    return VimOutcome {
                        handled: true,
                        clipboard_text: Some(self.yank_buffer.clone()),
                        ..Default::default()
                    };
                }
                _ => {}
            }
        }

        if self.mode.is_visual() {
            match ch {
                'v' => {
                    if self.mode == VimMode::Visual {
                        self.mode = VimMode::Normal;
                        self.visual_anchor = None;
                    } else {
                        self.mode = VimMode::Visual;
                    }
                    return VimOutcome {
                        handled: true,
                        ..Default::default()
                    };
                }
                'V' => {
                    if self.mode == VimMode::VisualLine {
                        self.mode = VimMode::Normal;
                        self.visual_anchor = None;
                    } else {
                        self.mode = VimMode::VisualLine;
                    }
                    return VimOutcome {
                        handled: true,
                        ..Default::default()
                    };
                }
                'y' => {
                    let ranges = self.visual_ranges(text, cursor);
                    let yanked = collect_ranges(text, &ranges);
                    let next_cursor = ranges.first().map(|&(s, _)| s).unwrap_or(cursor);
                    self.yank_kind = match self.mode {
                        VimMode::VisualLine => YankKind::Linewise,
                        VimMode::VisualBlock => YankKind::Blockwise,
                        _ => YankKind::Charwise,
                    };
                    self.yank_buffer = yanked.clone();
                    self.mode = VimMode::Normal;
                    self.visual_anchor = None;
                    return VimOutcome {
                        handled: true,
                        new_cursor: Some(next_cursor.min(text.chars().count())),
                        clipboard_text: Some(yanked),
                        ..Default::default()
                    };
                }
                'd' | 'x' => {
                    let ranges = self.visual_ranges(text, cursor);
                    if ranges.is_empty() {
                        self.mode = VimMode::Normal;
                        self.visual_anchor = None;
                        return VimOutcome {
                            handled: true,
                            ..Default::default()
                        };
                    }
                    self.push_undo(text, cursor);
                    let yanked = drain_ranges(text, &ranges);
                    let next_cursor = ranges.first().map(|&(s, _)| s).unwrap_or(cursor);
                    self.yank_kind = match self.mode {
                        VimMode::VisualLine => YankKind::Linewise,
                        VimMode::VisualBlock => YankKind::Blockwise,
                        _ => YankKind::Charwise,
                    };
                    self.yank_buffer = yanked.clone();
                    self.mode = VimMode::Normal;
                    self.visual_anchor = None;
                    return VimOutcome {
                        handled: true,
                        modified: true,
                        new_cursor: Some(next_cursor.min(text.chars().count())),
                        clipboard_text: Some(yanked),
                        ..Default::default()
                    };
                }
                'p' | 'P' => {
                    let ranges = self.visual_ranges(text, cursor);
                    if ranges.is_empty() {
                        self.mode = VimMode::Normal;
                        self.visual_anchor = None;
                        return VimOutcome {
                            handled: true,
                            ..Default::default()
                        };
                    }
                    self.push_undo(text, cursor);
                    drain_ranges(text, &ranges);
                    let insert_pos = ranges[0].0.min(text.chars().count());
                    insert_str_at(text, insert_pos, &self.yank_buffer);
                    self.mode = VimMode::Normal;
                    self.visual_anchor = None;
                    return VimOutcome {
                        handled: true,
                        modified: true,
                        new_cursor: Some(insert_pos.min(text.chars().count())),
                        ..Default::default()
                    };
                }
                _ => {}
            }
        }

        match ch {
            'v' => {
                self.mode = VimMode::Visual;
                self.visual_anchor = Some(cursor);
                VimOutcome {
                    handled: true,
                    ..Default::default()
                }
            }
            'V' => {
                self.mode = VimMode::VisualLine;
                self.visual_anchor = Some(cursor);
                VimOutcome {
                    handled: true,
                    ..Default::default()
                }
            }
            'Y' => {
                let (start, end, _) = line_delete_range(text, cursor);
                self.yank_buffer = slice_char_range(text, start, end);
                self.yank_kind = YankKind::Linewise;
                VimOutcome {
                    handled: true,
                    clipboard_text: Some(self.yank_buffer.clone()),
                    ..Default::default()
                }
            }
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
                if self.yank_kind == YankKind::Blockwise {
                    let (line_idx, col) = line_and_col(text, cursor);
                    let target_col = if cursor < len && nth_char(text, cursor) != Some('\n') {
                        col + 1
                    } else {
                        col
                    };
                    let new_cur = paste_blockwise(text, line_idx, target_col, &self.yank_buffer);
                    return VimOutcome {
                        handled: true,
                        modified: true,
                        new_cursor: Some(new_cur),
                        ..Default::default()
                    };
                }
                let paste_pos = if self.yank_kind == YankKind::Linewise || self.yank_buffer.ends_with('\n') {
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
            'P' => {
                if self.yank_buffer.is_empty() {
                    return VimOutcome {
                        handled: true,
                        ..Default::default()
                    };
                }
                self.push_undo(text, cursor);
                if self.yank_kind == YankKind::Blockwise {
                    let (line_idx, col) = line_and_col(text, cursor);
                    let new_cur = paste_blockwise(text, line_idx, col, &self.yank_buffer);
                    return VimOutcome {
                        handled: true,
                        modified: true,
                        new_cursor: Some(new_cur),
                        ..Default::default()
                    };
                }
                let paste_pos = if self.yank_kind == YankKind::Linewise || self.yank_buffer.ends_with('\n') {
                    line_start(text, cursor)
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

fn line_and_col(text: &str, cursor: usize) -> (usize, usize) {
    let mut line = 0;
    let mut col = 0;
    for (i, ch) in text.chars().enumerate() {
        if i == cursor {
            break;
        }
        if ch == '\n' {
            line += 1;
            col = 0;
        } else {
            col += 1;
        }
    }
    (line, col)
}

fn nth_line_start(text: &str, target_line: usize) -> usize {
    if target_line == 0 {
        return 0;
    }
    let mut line = 0;
    for (i, ch) in text.chars().enumerate() {
        if ch == '\n' {
            line += 1;
            if line == target_line {
                return i + 1;
            }
        }
    }
    text.chars().count()
}

fn collect_ranges(text: &str, ranges: &[(usize, usize)]) -> String {
    ranges
        .iter()
        .map(|&(s, e)| slice_char_range(text, s, e))
        .collect::<Vec<_>>()
        .join("\n")
}

fn drain_ranges(text: &mut String, ranges: &[(usize, usize)]) -> String {
    let collected = collect_ranges(text, ranges);
    for &(s, e) in ranges.iter().rev() {
        drain_char_range(text, s, e);
    }
    collected
}

fn paste_blockwise(text: &mut String, start_line: usize, target_col: usize, block: &str) -> usize {
    let block_lines: Vec<&str> = block.split('\n').collect();
    let mut first_insert_pos = None;
    for (offset, line_text) in block_lines.iter().enumerate() {
        let line_idx = start_line + offset;
        let total_lines = text.chars().filter(|&c| c == '\n').count() + 1;
        if line_idx >= total_lines {
            text.push('\n');
        }
        let ls = nth_line_start(text, line_idx);
        let le = line_end(text, ls);
        let line_len = le - ls;
        if line_len < target_col {
            let pad = " ".repeat(target_col - line_len);
            insert_str_at(text, le, &pad);
        }
        let insert_pos = ls + target_col;
        if first_insert_pos.is_none() {
            first_insert_pos = Some(insert_pos);
        }
        insert_str_at(text, insert_pos, line_text);
    }
    first_insert_pos.unwrap_or(0)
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

    #[test]
    fn visual_char_and_line_yank_delete_paste() {
        let mut vim = VimState::default();
        let mut text = "hello world\nsecond line".to_string();

        // Enter Visual mode at 0, move to 4 ('o'), yank "hello"
        vim.handle_normal_char('v', &mut text, 0);
        assert_eq!(vim.mode, VimMode::Visual);
        let out = vim.handle_normal_char('y', &mut text, 4);
        assert_eq!(vim.mode, VimMode::Normal);
        assert_eq!(out.clipboard_text.as_deref(), Some("hello"));

        // P pastes before cursor
        let out = vim.handle_normal_char('P', &mut text, 0);
        assert!(out.modified);
        assert_eq!(text, "hellohello world\nsecond line");

        // VisualLine delete
        let mut text = "one\ntwo\nthree".to_string();
        vim.handle_normal_char('V', &mut text, 4);
        assert_eq!(vim.mode, VimMode::VisualLine);
        let out = vim.handle_normal_char('d', &mut text, 4);
        assert_eq!(vim.mode, VimMode::Normal);
        assert_eq!(text, "one\nthree");
        assert_eq!(out.clipboard_text.as_deref(), Some("two\n"));
    }

    #[test]
    fn visual_block_and_uppercase_y_p() {
        let mut vim = VimState::default();
        let mut text = "abcd\nefgh\nijkl".to_string();

        // Ctrl+V at (0, 1) 'b' to (2, 2) 'k' -> "bc\nfg\njk"
        vim.handle_ctrl_v(1);
        assert_eq!(vim.mode, VimMode::VisualBlock);
        let out = vim.handle_normal_char('y', &mut text, 12);
        assert_eq!(vim.mode, VimMode::Normal);
        assert_eq!(out.clipboard_text.as_deref(), Some("bc\nfg\njk"));

        // P pastes blockwise at (0, 0)
        let out = vim.handle_normal_char('P', &mut text, 0);
        assert!(out.modified);
        assert_eq!(text, "bcabcd\nfgefgh\njkijkl");

        // Y yanks whole line, P pastes above
        let mut text = "first\nsecond\nthird".to_string();
        let out = vim.handle_normal_char('Y', &mut text, 6);
        assert_eq!(out.clipboard_text.as_deref(), Some("second\n"));
        vim.handle_normal_char('P', &mut text, 0);
        assert_eq!(text, "second\nfirst\nsecond\nthird");
    }
}
