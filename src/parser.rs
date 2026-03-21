use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;

use crate::json::{stringify_string, stringify_string_array};
use crate::profile::{load_profile, Profile};
use crate::session::now_secs;

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
struct MathKey {
    source: String,
    display: bool,
    context: String,
}

#[derive(Clone, Debug)]
struct MathSeed {
    source: String,
    display: bool,
    context: String,
    offset: usize,
}

#[derive(Clone, Debug)]
struct MathItem {
    id: i64,
    source: String,
    display: bool,
    context: String,
}

#[derive(Default)]
struct TerminalScreen {
    lines: Vec<Vec<char>>,
    row: usize,
    col: usize,
    pending_escape: String,
    saved_cursor: Option<(usize, usize)>,
}

impl TerminalScreen {
    fn new() -> Self {
        Self {
            lines: vec![Vec::new()],
            row: 0,
            col: 0,
            pending_escape: String::new(),
            saved_cursor: None,
        }
    }

    fn render_text(&self) -> String {
        let mut rendered: Vec<String> = self
            .lines
            .iter()
            .map(|line| {
                let mut value: String = line.iter().collect();
                while value.ends_with(' ') {
                    value.pop();
                }
                value
            })
            .collect();
        while rendered
            .last()
            .map(|value| value.is_empty())
            .unwrap_or(false)
        {
            rendered.pop();
        }
        rendered.join("\n")
    }

    fn apply(&mut self, chunk: &[u8]) {
        let mut text = self.pending_escape.clone();
        text.push_str(&String::from_utf8_lossy(chunk));
        self.pending_escape.clear();

        let mut index = 0;
        while index < text.len() {
            let ch = text.as_bytes()[index];
            if ch == 0x1b {
                match self.consume_escape(&text, index) {
                    Some((sequence, next)) => {
                        self.apply_escape(sequence);
                        index = next;
                        continue;
                    }
                    None => {
                        self.pending_escape = text[index..].to_string();
                        break;
                    }
                }
            }

            let next = text[index..]
                .char_indices()
                .nth(1)
                .map(|(offset, _)| index + offset)
                .unwrap_or(text.len());
            let value = text[index..next].chars().next().unwrap_or('\0');
            self.apply_char(value);
            index = next;
        }
    }

    fn consume_escape<'a>(&self, text: &'a str, start: usize) -> Option<(&'a str, usize)> {
        if start + 1 >= text.len() {
            return None;
        }

        let bytes = text.as_bytes();
        match bytes[start + 1] {
            b'[' => {
                let mut index = start + 2;
                while index < bytes.len() {
                    let ch = bytes[index];
                    if (b'@'..=b'~').contains(&ch) {
                        return Some((&text[start..index + 1], index + 1));
                    }
                    index += 1;
                }
                None
            }
            b']' | b'P' | b'^' | b'_' => {
                let mut index = start + 2;
                while index < bytes.len() {
                    if bytes[index] == 0x07 {
                        return Some((&text[start..index + 1], index + 1));
                    }
                    if bytes[index] == 0x1b && index + 1 < bytes.len() && bytes[index + 1] == b'\\'
                    {
                        return Some((&text[start..index + 2], index + 2));
                    }
                    index += 1;
                }
                None
            }
            _ => Some((&text[start..start + 2], start + 2)),
        }
    }

    fn apply_escape(&mut self, sequence: &str) {
        if let Some(rest) = sequence.strip_prefix("\x1b[") {
            let final_char = rest.chars().last().unwrap_or('m');
            let params = &rest[..rest.len().saturating_sub(final_char.len_utf8())];
            self.apply_csi(params, final_char);
            return;
        }

        if sequence == "\x1b7" || sequence == "\x1b[s" {
            self.saved_cursor = Some((self.row, self.col));
            return;
        }

        if (sequence == "\x1b8" || sequence == "\x1b[u") && self.saved_cursor.is_some() {
            if let Some((row, col)) = self.saved_cursor {
                self.row = row;
                self.col = col;
                self.ensure_position();
            }
        }
    }

    fn parse_csi_params(params: &str) -> Vec<i64> {
        if params.is_empty() {
            return Vec::new();
        }
        params
            .split(';')
            .map(|part| {
                let normalized = part
                    .trim_start_matches(|c| matches!(c, '<' | '=' | '>' | '?'))
                    .split(':')
                    .next()
                    .unwrap_or("");
                if normalized.is_empty() {
                    0
                } else {
                    normalized
                        .chars()
                        .skip_while(|ch| !ch.is_ascii_digit() && *ch != '-')
                        .collect::<String>()
                        .parse::<i64>()
                        .unwrap_or(0)
                }
            })
            .collect()
    }

    fn csi_param(params: &[i64], index: usize, default: i64, zero_is_default: bool) -> i64 {
        let Some(value) = params.get(index).copied() else {
            return default;
        };
        if zero_is_default && value == 0 {
            default
        } else {
            value
        }
    }

    fn apply_csi(&mut self, params_text: &str, final_char: char) {
        let params = Self::parse_csi_params(params_text);
        let amount = Self::csi_param(&params, 0, 1, true).max(1) as usize;

        match final_char {
            'A' => self.row = self.row.saturating_sub(amount),
            'B' => self.row += amount,
            'C' => self.col += amount,
            'D' => self.col = self.col.saturating_sub(amount),
            'E' => {
                self.row += amount;
                self.col = 0;
            }
            'F' => {
                self.row = self.row.saturating_sub(amount);
                self.col = 0;
            }
            'G' => self.col = Self::csi_param(&params, 0, 1, true).saturating_sub(1) as usize,
            'H' | 'f' => {
                self.row = Self::csi_param(&params, 0, 1, true).saturating_sub(1) as usize;
                self.col = Self::csi_param(&params, 1, 1, true).saturating_sub(1) as usize;
            }
            'J' => self.erase_in_display(Self::csi_param(&params, 0, 0, false) as usize),
            'K' => self.erase_in_line(Self::csi_param(&params, 0, 0, false) as usize),
            '@' => self.insert_blank_chars(amount),
            'P' => self.delete_chars(amount),
            'X' => self.erase_chars(amount),
            'L' => self.insert_lines(amount),
            'M' => self.delete_lines(amount),
            _ => {}
        }

        self.ensure_position();
    }

    fn ensure_position(&mut self) {
        while self.lines.len() <= self.row {
            self.lines.push(Vec::new());
        }
    }

    fn current_line(&mut self) -> &mut Vec<char> {
        self.ensure_position();
        &mut self.lines[self.row]
    }

    fn apply_char(&mut self, ch: char) {
        match ch {
            '\n' => {
                self.row += 1;
                self.col = 0;
                self.ensure_position();
            }
            '\r' => self.col = 0,
            '\u{08}' => self.col = self.col.saturating_sub(1),
            '\t' => {
                let spaces = 8 - (self.col % 8);
                for _ in 0..spaces {
                    self.write_char(' ');
                }
            }
            '\0' | '\u{07}' | '\u{0b}' | '\u{0c}' => {}
            c if c.is_control() => {}
            c => self.write_char(c),
        }
    }

    fn write_char(&mut self, ch: char) {
        let col = self.col;
        let line = self.current_line();
        while line.len() < col {
            line.push(' ');
        }
        if col == line.len() {
            line.push(ch);
        } else {
            line[col] = ch;
        }
        self.col += 1;
    }

    fn erase_in_line(&mut self, mode: usize) {
        let col = self.col;
        let line = self.current_line();
        match mode {
            1 => {
                let limit = (col + 1).min(line.len());
                for cell in line.iter_mut().take(limit) {
                    *cell = ' ';
                }
            }
            2 => line.clear(),
            _ => {
                if col < line.len() {
                    line.truncate(col);
                }
            }
        }
    }

    fn erase_in_display(&mut self, mode: usize) {
        self.ensure_position();
        match mode {
            1 => {
                for row in 0..self.row {
                    self.lines[row].clear();
                }
                self.erase_in_line(1);
            }
            2 => {
                self.lines = vec![Vec::new()];
                self.row = 0;
                self.col = 0;
            }
            _ => {
                self.erase_in_line(0);
                self.lines.truncate(self.row + 1);
            }
        }
    }

    fn insert_blank_chars(&mut self, amount: usize) {
        let col = self.col;
        let line = self.current_line();
        while line.len() < col {
            line.push(' ');
        }
        for _ in 0..amount {
            line.insert(col, ' ');
        }
    }

    fn delete_chars(&mut self, amount: usize) {
        let col = self.col;
        let line = self.current_line();
        if col < line.len() {
            let end = (col + amount).min(line.len());
            line.drain(col..end);
        }
    }

    fn erase_chars(&mut self, amount: usize) {
        let col = self.col;
        let line = self.current_line();
        let end = (col + amount).min(line.len());
        for cell in line.iter_mut().take(end).skip(col) {
            *cell = ' ';
        }
    }

    fn insert_lines(&mut self, amount: usize) {
        self.ensure_position();
        for _ in 0..amount {
            self.lines.insert(self.row, Vec::new());
        }
    }

    fn delete_lines(&mut self, amount: usize) {
        self.ensure_position();
        let end = (self.row + amount).min(self.lines.len());
        self.lines.drain(self.row..end);
        if self.lines.is_empty() {
            self.lines.push(Vec::new());
            self.row = 0;
        } else {
            self.row = self.row.min(self.lines.len() - 1);
        }
    }
}

fn normalize_text(text: &str) -> String {
    let normalized = text.replace("\r\n", "\n");
    let mut out = String::with_capacity(normalized.len());
    let mut newline_run = 0;
    for ch in normalized.chars() {
        if ch == '\n' {
            newline_run += 1;
            if newline_run <= 2 {
                out.push('\n');
            }
        } else {
            newline_run = 0;
            out.push(ch);
        }
    }
    out
}

fn transcript_body(text: &str) -> &str {
    text.split_once("\n\n---\n\n")
        .map(|(_, body)| body)
        .unwrap_or(text)
}

fn looks_noisy(text: &str, profile: &Profile) -> bool {
    if ansi_fragment_match(text) {
        return true;
    }
    if text.matches("\\[").count() > 1 || text.matches("\\]").count() > 1 {
        return true;
    }
    if text.matches("\\(").count() > 1 || text.matches("\\)").count() > 1 {
        return true;
    }
    profile
        .noise_markers
        .iter()
        .any(|marker| text.contains(marker))
}

fn ansi_fragment_match(text: &str) -> bool {
    let Some(rest) = text.strip_prefix("\\[") else {
        return false;
    };
    let mut parts = rest.split(';');
    let Some(first) = parts.next() else {
        return false;
    };
    if !(1..=3).contains(&first.len()) || !first.chars().all(|ch| ch.is_ascii_digit()) {
        return false;
    }
    let mut count = 0;
    for part in parts {
        let digits: String = part.chars().take_while(|ch| ch.is_ascii_digit()).collect();
        if !(1..=3).contains(&digits.len()) {
            return false;
        }
        count += 1;
    }
    count > 0
}

fn looks_math_block(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.iter().any(|value| matches!(*value, b'_' | b'^')) {
        return true;
    }
    for window in bytes.windows(2) {
        if window[0] == b'\\' && (window[1] as char).is_ascii_alphabetic() {
            return true;
        }
    }
    false
}

fn normalize_plain_bracket_body(body: &str) -> String {
    body.lines()
        .map(|line| {
            let stripped = line.trim();
            if let Some(rest) = stripped.strip_prefix("# ") {
                if looks_math_block(rest) {
                    return rest.to_string();
                }
            }
            stripped.to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

fn collect_wrapped_matches(
    text: &str,
    open: &str,
    close: &str,
    display: bool,
    profile: &Profile,
) -> Vec<MathSeed> {
    let mut matches = Vec::new();
    let mut search_from = 0;
    while let Some(start_rel) = text[search_from..].find(open) {
        let start = search_from + start_rel;
        let content_start = start + open.len();
        let Some(end_rel) = text[content_start..].find(close) else {
            break;
        };
        let end = content_start + end_rel + close.len();
        let source = text[start..end].trim().to_string();
        search_from = end;
        if source.len() <= open.len() + close.len() || looks_noisy(&source, profile) {
            continue;
        }
        let line_start = text[..start]
            .rfind('\n')
            .map(|value| value + 1)
            .unwrap_or(0);
        let line_end = text[end..]
            .find('\n')
            .map(|value| end + value)
            .unwrap_or(text.len());
        let line_text = text[line_start..line_end].trim().to_string();
        if !display && looks_noisy(&line_text, profile) {
            continue;
        }
        let context = if line_text.is_empty()
            || looks_noisy(&line_text, profile)
            || line_text.len() > profile.max_context_length
        {
            source.clone()
        } else {
            line_text
        };
        matches.push(MathSeed {
            source,
            display,
            context,
            offset: start,
        });
    }
    matches
}

fn collect_inline_dollar_matches(text: &str, profile: &Profile) -> Vec<MathSeed> {
    let bytes = text.as_bytes();
    let mut matches = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != b'$' {
            index += 1;
            continue;
        }
        if index > 0 && matches!(bytes[index - 1], b'\\' | b'$') {
            index += 1;
            continue;
        }
        if bytes.get(index + 1) == Some(&b'$') {
            index += 1;
            continue;
        }

        let mut cursor = index + 1;
        let mut end = None;
        while cursor < bytes.len() {
            if bytes[cursor] == b'\n' {
                break;
            }
            if bytes[cursor] == b'$'
                && bytes.get(cursor.saturating_sub(1)) != Some(&b'\\')
                && bytes.get(cursor + 1) != Some(&b'$')
            {
                end = Some(cursor);
                break;
            }
            cursor += 1;
        }

        if let Some(end_index) = end {
            let source = text[index..=end_index].trim().to_string();
            if !source.is_empty() && !looks_noisy(&source, profile) {
                let line_start = text[..index]
                    .rfind('\n')
                    .map(|value| value + 1)
                    .unwrap_or(0);
                let line_end = text[end_index + 1..]
                    .find('\n')
                    .map(|value| end_index + 1 + value)
                    .unwrap_or(text.len());
                let line_text = text[line_start..line_end].trim().to_string();
                if !looks_noisy(&line_text, profile) {
                    let context = if line_text.is_empty()
                        || looks_noisy(&line_text, profile)
                        || line_text.len() > profile.max_context_length
                    {
                        source.clone()
                    } else {
                        line_text
                    };
                    matches.push(MathSeed {
                        source,
                        display: false,
                        context,
                        offset: index,
                    });
                }
            }
            index = end_index + 1;
        } else {
            index += 1;
        }
    }
    matches
}

fn add_plain_bracket_matches(text: &str, profile: &Profile, matches: &mut Vec<MathSeed>) {
    if profile.name != "codex" {
        return;
    }

    let mut offset = 0;
    let mut lines = Vec::new();
    for segment in text.split_inclusive('\n') {
        let line = segment.strip_suffix('\n').unwrap_or(segment);
        lines.push((offset, line.to_string()));
        offset += segment.len();
    }
    if !text.ends_with('\n') && !text.is_empty() {
        let last_start = text.rfind('\n').map(|value| value + 1).unwrap_or(0);
        if lines.last().map(|entry| entry.0) != Some(last_start) {
            lines.push((last_start, text[last_start..].to_string()));
        }
    }

    let mut index = 0;
    while index < lines.len() {
        let (line_start, line) = &lines[index];
        let indent_len = line
            .bytes()
            .take_while(|byte| matches!(*byte, b' ' | b'\t'))
            .count();
        let indent = &line[..indent_len];
        if line[indent_len..].trim() != "[" {
            index += 1;
            continue;
        }

        let mut body_lines = Vec::new();
        let mut cursor = index + 1;
        let mut close_found = false;
        while cursor < lines.len() {
            let (_, candidate) = &lines[cursor];
            if candidate.starts_with(indent) && candidate[indent.len()..].trim() == "]" {
                close_found = true;
                break;
            }
            body_lines.push(candidate.clone());
            cursor += 1;
        }

        if close_found {
            let body = normalize_plain_bracket_body(&body_lines.join("\n"));
            if !body.is_empty() && !looks_noisy(&body, profile) && looks_math_block(&body) {
                let source = format!("\\[\n{}\n\\]", body);
                matches.push(MathSeed {
                    source: source.clone(),
                    display: true,
                    context: source,
                    offset: *line_start,
                });
            }
            index = cursor + 1;
        } else {
            index += 1;
        }
    }
}

fn extract_math_matches(text: &str, profile: &Profile) -> Vec<MathSeed> {
    let body = transcript_body(text);
    let mut matches = Vec::new();
    matches.extend(collect_wrapped_matches(body, "$$", "$$", true, profile));
    matches.extend(collect_wrapped_matches(body, "\\[", "\\]", true, profile));
    matches.extend(collect_wrapped_matches(body, "\\(", "\\)", false, profile));
    matches.extend(collect_inline_dollar_matches(body, profile));
    add_plain_bracket_matches(body, profile, &mut matches);
    matches.sort_by_key(|item| item.offset);
    matches
}

fn assign_math_ids(
    items: Vec<MathSeed>,
    previous_items: &[MathItem],
    mut next_id: i64,
) -> (Vec<MathItem>, i64) {
    let mut buckets: HashMap<MathKey, Vec<i64>> = HashMap::new();
    for item in previous_items {
        let key = MathKey {
            source: item.source.clone(),
            display: item.display,
            context: item.context.clone(),
        };
        buckets.entry(key).or_default().push(item.id);
    }

    let mut seen: HashMap<MathKey, usize> = HashMap::new();
    let mut assigned = Vec::with_capacity(items.len());
    for item in items {
        let key = MathKey {
            source: item.source.clone(),
            display: item.display,
            context: item.context.clone(),
        };
        let occurrence = seen.entry(key.clone()).or_insert(0);
        let bucket = buckets.get(&key).cloned().unwrap_or_default();
        let item_id = if *occurrence < bucket.len() {
            bucket[*occurrence]
        } else {
            let value = next_id;
            next_id += 1;
            value
        };
        *occurrence += 1;
        assigned.push(MathItem {
            id: item_id,
            source: item.source,
            display: item.display,
            context: item.context,
        });
    }

    (assigned, next_id)
}

fn stringify_math_item(item: &MathItem, indent: &str) -> String {
    format!(
        "{{\n{indent}  \"id\": {},\n{indent}  \"source\": {},\n{indent}  \"display\": {},\n{indent}  \"context\": {}\n{indent}}}",
        item.id,
        stringify_string(&item.source),
        if item.display { "true" } else { "false" },
        stringify_string(&item.context),
    )
}

fn write_math_feed(
    path: &Path,
    command: &[String],
    profile: &Profile,
    text: &str,
    previous_items: &[MathItem],
    next_id: i64,
) -> io::Result<(Vec<MathItem>, Vec<MathItem>, i64)> {
    let (all_items, next_id) =
        assign_math_ids(extract_math_matches(text, profile), previous_items, next_id);
    let items = if all_items.len() > 20 {
        all_items[all_items.len() - 20..].to_vec()
    } else {
        all_items.clone()
    };
    let latest = items
        .last()
        .map(|item| stringify_math_item(item, "    "))
        .unwrap_or_else(|| "null".to_string());
    let mut rendered_items = String::new();
    for (index, item) in items.iter().enumerate() {
        if index > 0 {
            rendered_items.push_str(",\n");
        }
        rendered_items.push_str("    ");
        rendered_items.push_str(&stringify_math_item(item, "    "));
    }
    let payload = format!(
        "{{\n  \"command\": {},\n  \"profile\": {},\n  \"updated_at\": {},\n  \"item_count\": {},\n  \"latest\": {},\n  \"items\": [\n{}\n  ]\n}}\n",
        stringify_string_array(command),
        stringify_string(&profile.name),
        now_secs(),
        items.len(),
        latest,
        rendered_items
    );
    fs::write(path, payload)?;
    Ok((items, all_items, next_id))
}

fn write_status(
    path: &Path,
    session_id: &str,
    command: &[String],
    profile: &Profile,
    preview_path: &Path,
    math_path: &Path,
    math_count: usize,
    running: bool,
    ended_at: Option<f64>,
) -> io::Result<()> {
    let ended_value = ended_at
        .map(|value| value.to_string())
        .unwrap_or_else(|| "null".to_string());
    let payload = format!(
        "{{\n  \"session_id\": {},\n  \"command\": {},\n  \"profile\": {},\n  \"preview\": {},\n  \"math\": {},\n  \"math_count\": {},\n  \"updated_at\": {},\n  \"running\": {},\n  \"ended_at\": {}\n}}\n",
        stringify_string(session_id),
        stringify_string_array(command),
        stringify_string(&profile.name),
        stringify_string(&preview_path.display().to_string()),
        stringify_string(&math_path.display().to_string()),
        math_count,
        now_secs(),
        if running { "true" } else { "false" },
        ended_value
    );
    fs::write(path, payload)
}

pub fn compat_main(args: &[String]) -> i32 {
    if args.len() < 8 {
        eprintln!("usage: stream_to_markdown.py FIFO PREVIEW_MD STATUS_JSON RAW_LOG MATH_JSON PROFILE_JSON SESSION_ID COMMAND...");
        return 2;
    }

    let fifo_path = Path::new(&args[0]);
    let preview_path = Path::new(&args[1]);
    let status_path = Path::new(&args[2]);
    let raw_log_path = Path::new(&args[3]);
    let math_path = Path::new(&args[4]);
    let profile_path = Path::new(&args[5]);
    let session_id = &args[6];
    let command: Vec<String> = args[7..].to_vec();

    let profile = match load_profile(profile_path) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("{error}");
            return 1;
        }
    };

    for parent in [
        preview_path.parent(),
        status_path.parent(),
        raw_log_path.parent(),
        math_path.parent(),
    ]
    .into_iter()
    .flatten()
    {
        if let Err(error) = fs::create_dir_all(parent) {
            eprintln!("{error}");
            return 1;
        }
    }

    let header = format!(
        "# termath transcript\n\nCommand: `{}`\n\nProfile: `{}`\n\n---\n\n",
        command.join(" "),
        profile.name
    );
    if fs::write(preview_path, &header).is_err()
        || write_status(
            status_path,
            session_id,
            &command,
            &profile,
            preview_path,
            math_path,
            0,
            true,
            None,
        )
        .is_err()
    {
        return 1;
    }

    let mut screen = TerminalScreen::new();
    let mut previous_items = Vec::new();
    let mut next_id = 1;
    if let Ok((_, all_items, updated_next)) = write_math_feed(
        math_path,
        &command,
        &profile,
        &header,
        &previous_items,
        next_id,
    ) {
        previous_items = all_items;
        next_id = updated_next;
    } else {
        return 1;
    }

    let mut fifo = match File::open(fifo_path) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("{error}");
            return 1;
        }
    };
    let mut raw_log = match OpenOptions::new()
        .create(true)
        .append(true)
        .open(raw_log_path)
    {
        Ok(value) => value,
        Err(error) => {
            eprintln!("{error}");
            return 1;
        }
    };
    let mut buffer = [0_u8; 4096];
    loop {
        let bytes_read = match fifo.read(&mut buffer) {
            Ok(value) => value,
            Err(error) => {
                eprintln!("{error}");
                return 1;
            }
        };
        if bytes_read == 0 {
            break;
        }
        if raw_log.write_all(&buffer[..bytes_read]).is_err() || raw_log.flush().is_err() {
            return 1;
        }
        screen.apply(&buffer[..bytes_read]);
        let normalized = normalize_text(&format!("{}{}", header, screen.render_text()));
        if fs::write(preview_path, &normalized).is_err() {
            return 1;
        }
        let (items, all_items, updated_next) = match write_math_feed(
            math_path,
            &command,
            &profile,
            &normalized,
            &previous_items,
            next_id,
        ) {
            Ok(value) => value,
            Err(_) => return 1,
        };
        previous_items = all_items;
        next_id = updated_next;
        if write_status(
            status_path,
            session_id,
            &command,
            &profile,
            preview_path,
            math_path,
            items.len(),
            true,
            None,
        )
        .is_err()
        {
            return 1;
        }
    }

    let normalized = normalize_text(&format!(
        "{}{}\n\n---\n\nSession ended.\n",
        header,
        screen.render_text()
    ));
    if fs::write(preview_path, &normalized).is_err() {
        return 1;
    }
    let (items, _, _) = match write_math_feed(
        math_path,
        &command,
        &profile,
        &normalized,
        &previous_items,
        next_id,
    ) {
        Ok(value) => value,
        Err(_) => return 1,
    };
    if write_status(
        status_path,
        session_id,
        &command,
        &profile,
        preview_path,
        math_path,
        items.len(),
        false,
        Some(now_secs()),
    )
    .is_err()
    {
        return 1;
    }

    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(name: &str) -> Profile {
        Profile {
            name: name.to_string(),
            noise_markers: if name == "codex" {
                vec![
                    "›".to_string(),
                    "·".to_string(),
                    "Booting MCP".to_string(),
                    "gpt-".to_string(),
                    "~/".to_string(),
                    "/Desktop/".to_string(),
                ]
            } else {
                Vec::new()
            },
            max_context_length: 180,
        }
    }

    #[test]
    fn terminal_screen_applies_cursor_redraw() {
        let mut screen = TerminalScreen::new();
        screen.apply(b"Draft: $x$\r\x1b[2KDraft: $x+1$\n");
        assert_eq!(screen.render_text(), "Draft: $x+1$");
    }

    #[test]
    fn extract_math_matches_keeps_inline_and_display_math() {
        let text = "# termath transcript\n\n---\n\nEuler: $e^{i\\pi}+1=0$\n\n$$x^2$$\n";
        let matches = extract_math_matches(text, &profile("default"));
        assert_eq!(matches.len(), 2);
        assert_eq!(matches[0].source, "$e^{i\\pi}+1=0$");
        assert_eq!(matches[1].source, "$$x^2$$");
    }

    #[test]
    fn codex_plain_bracket_math_is_detected() {
        let text = "# termath transcript\n\n---\n\nAnswer:\n  [\n  u_i=\\sum_j w_j x_j \\kappa(\\Delta_{ij})\n  ]\n";
        let matches = extract_math_matches(text, &profile("codex"));
        assert_eq!(matches.len(), 1);
        assert_eq!(
            matches[0].source,
            "\\[\nu_i=\\sum_j w_j x_j \\kappa(\\Delta_{ij})\n\\]"
        );
    }

    #[test]
    fn stable_ids_survive_trimming() {
        let text = (1..=22)
            .map(|value| format!("${value}$\n"))
            .collect::<String>();
        let seeds = extract_math_matches(&format!("# termath transcript\n\n---\n\n{text}"), &profile("default"));
        let (items, next_id) = assign_math_ids(seeds, &[], 1);
        assert_eq!(next_id, 23);
        let trimmed = items[items.len() - 20..].to_vec();
        assert_eq!(trimmed[0].id, 3);
        assert_eq!(trimmed.last().map(|item| item.id), Some(22));
    }
}
