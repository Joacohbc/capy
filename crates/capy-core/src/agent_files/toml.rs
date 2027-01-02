//! Reads `name` and `description` from the head of a Codex subagent TOML file.

pub(super) fn parse_head(text: &str) -> (Option<String>, Option<String>) {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut parser = Parser { text, pos: 0, name: None, description: None };
    parser.run();
    (parser.name, parser.description)
}

enum ParsedString {
    Done(String),
    Incomplete,
}

enum ValueOutcome {
    String(String),
    Other,
    Incomplete,
}

struct Parser<'a> {
    text: &'a str,
    pos: usize,
    name: Option<String>,
    description: Option<String>,
}

impl Parser<'_> {
    fn rest(&self) -> &str {
        &self.text[self.pos..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        Some(c)
    }

    fn starts_with(&self, prefix: &str) -> bool {
        self.rest().starts_with(prefix)
    }

    fn skip_inline_ws(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t')) {
            self.bump();
        }
    }

    fn skip_comment(&mut self) {
        while let Some(c) = self.bump() {
            if c == '\n' {
                break;
            }
        }
    }

    fn skip_trivia(&mut self) {
        loop {
            match self.peek() {
                Some(' ' | '\t' | '\r' | '\n') => drop(self.bump()),
                Some('#') => self.skip_comment(),
                _ => return,
            }
        }
    }

    fn run(&mut self) {
        loop {
            self.skip_trivia();
            if matches!(self.peek(), None | Some('[')) {
                return;
            }
            if !self.parse_pair() {
                return;
            }
        }
    }

    fn parse_pair(&mut self) -> bool {
        let Some(key) = self.parse_key_path() else { return false; };
        self.skip_inline_ws();
        if self.peek() != Some('=') {
            return false;
        }
        self.bump();
        self.skip_inline_ws();
        match self.parse_value() {
            ValueOutcome::Incomplete => return false,
            ValueOutcome::String(value) => self.assign(key.as_deref(), value),
            ValueOutcome::Other => {}
        }
        self.finish_line()
    }

    fn assign(&mut self, key: Option<&str>, value: String) {
        match key {
            Some("name") => self.name = Some(value),
            Some("description") => self.description = Some(value),
            _ => {}
        }
    }

    fn parse_key_path(&mut self) -> Option<Option<String>> {
        self.skip_inline_ws();
        let first = self.parse_key_segment()?;
        self.skip_inline_ws();
        if self.peek() != Some('.') {
            return Some(Some(first));
        }
        loop {
            self.bump();
            self.skip_inline_ws();
            self.parse_key_segment()?;
            self.skip_inline_ws();
            if self.peek() != Some('.') {
                return Some(None);
            }
        }
    }

    fn parse_key_segment(&mut self) -> Option<String> {
        let parsed = match self.peek()? {
            '"' => self.parse_basic(),
            '\'' => self.parse_literal(),
            _ => return self.parse_bare_key(),
        };
        match parsed {
            ParsedString::Done(value) => Some(value),
            ParsedString::Incomplete => None,
        }
    }

    fn parse_bare_key(&mut self) -> Option<String> {
        let start = self.pos;
        while self.peek().is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-')) {
            self.bump();
        }
        (self.pos > start).then(|| self.text[start..self.pos].to_owned())
    }

    fn parse_value(&mut self) -> ValueOutcome {
        let parsed = if self.starts_with("\"\"\"") {
            self.parse_multiline_basic()
        } else if self.starts_with("'''") {
            self.parse_multiline_literal()
        } else if self.starts_with("\"") {
            self.parse_basic()
        } else if self.starts_with("'") {
            self.parse_literal()
        } else {
            self.skip_other_value();
            return ValueOutcome::Other;
        };
        match parsed {
            ParsedString::Done(value) => ValueOutcome::String(value),
            ParsedString::Incomplete => ValueOutcome::Incomplete,
        }
    }

    fn skip_other_value(&mut self) {
        let mut depth = 0usize;
        loop {
            let Some(c) = self.peek() else { return; };
            match c {
                '"' | '\'' => self.skip_string_token(),
                '[' | '{' => {
                    depth += 1;
                    self.bump();
                }
                ']' | '}' => {
                    depth = depth.saturating_sub(1);
                    self.bump();
                }
                '#' if depth == 0 => return,
                '#' => self.skip_comment(),
                '\r' | '\n' if depth == 0 => return,
                _ => drop(self.bump()),
            }
        }
    }

    fn skip_string_token(&mut self) {
        let _ = if self.starts_with("\"\"\"") {
            self.parse_multiline_basic()
        } else if self.starts_with("'''") {
            self.parse_multiline_literal()
        } else if self.starts_with("\"") {
            self.parse_basic()
        } else {
            self.parse_literal()
        };
    }

    fn parse_basic(&mut self) -> ParsedString {
        self.bump();
        let mut out = String::new();
        loop {
            let Some(c) = self.bump() else { return ParsedString::Incomplete; };
            match c {
                '"' => return ParsedString::Done(out),
                '\n' | '\r' => return ParsedString::Incomplete,
                '\\' => {
                    if !self.read_escape(&mut out) {
                        return ParsedString::Incomplete;
                    }
                }
                other => out.push(other),
            }
        }
    }

    fn parse_literal(&mut self) -> ParsedString {
        self.bump();
        let mut out = String::new();
        loop {
            let Some(c) = self.bump() else { return ParsedString::Incomplete; };
            match c {
                '\'' => return ParsedString::Done(out),
                '\n' | '\r' => return ParsedString::Incomplete,
                other => out.push(other),
            }
        }
    }

    fn parse_multiline_basic(&mut self) -> ParsedString {
        self.pos += 3;
        self.trim_initial_newline();
        let mut out = String::new();
        loop {
            if self.peek() == Some('"') {
                let quotes = self.take_quotes('"');
                if quotes >= 3 {
                    for _ in 0..quotes - 3 {
                        out.push('"');
                    }
                    return ParsedString::Done(out);
                }
                for _ in 0..quotes {
                    out.push('"');
                }
                continue;
            }
            let Some(c) = self.bump() else { return ParsedString::Incomplete; };
            match c {
                '\\' if self.line_continuation_ahead() => self.skip_line_continuation(),
                '\\' => {
                    if !self.read_escape(&mut out) {
                        return ParsedString::Incomplete;
                    }
                }
                other => out.push(other),
            }
        }
    }

    fn parse_multiline_literal(&mut self) -> ParsedString {
        self.pos += 3;
        self.trim_initial_newline();
        let mut out = String::new();
        loop {
            if self.peek() == Some('\'') {
                let quotes = self.take_quotes('\'');
                if quotes >= 3 {
                    for _ in 0..quotes - 3 {
                        out.push('\'');
                    }
                    return ParsedString::Done(out);
                }
                for _ in 0..quotes {
                    out.push('\'');
                }
                continue;
            }
            let Some(c) = self.bump() else { return ParsedString::Incomplete; };
            out.push(c);
        }
    }

    fn trim_initial_newline(&mut self) {
        if self.starts_with("\r\n") {
            self.pos += 2;
        } else if self.starts_with("\n") {
            self.pos += 1;
        }
    }

    fn take_quotes(&mut self, quote: char) -> usize {
        let mut quotes = 0;
        while self.peek() == Some(quote) {
            self.bump();
            quotes += 1;
        }
        quotes
    }

    fn line_continuation_ahead(&self) -> bool {
        for c in self.rest().chars() {
            match c {
                ' ' | '\t' => {}
                '\r' | '\n' => return true,
                _ => return false,
            }
        }
        false
    }

    fn skip_line_continuation(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t' | '\r' | '\n')) {
            self.bump();
        }
    }

    fn read_escape(&mut self, out: &mut String) -> bool {
        let Some(c) = self.bump() else { return false; };
        out.push(match c {
            'b' => '\u{8}',
            't' => '\t',
            'n' => '\n',
            'f' => '\u{c}',
            'r' => '\r',
            'e' => '\u{1b}',
            'x' => return self.read_hex_char(out, 2),
            'u' => return self.read_hex_char(out, 4),
            'U' => return self.read_hex_char(out, 8),
            other => other,
        });
        true
    }

    fn read_hex_char(&mut self, out: &mut String, digits: usize) -> bool {
        let mut code = 0u32;
        for _ in 0..digits {
            let Some(c) = self.bump() else { return false; };
            let Some(digit) = c.to_digit(16) else { return false; };
            code = code * 16 + digit;
        }
        match char::from_u32(code) {
            Some(c) => {
                out.push(c);
                true
            }
            None => false,
        }
    }

    fn finish_line(&mut self) -> bool {
        self.skip_inline_ws();
        if self.peek() == Some('#') {
            self.skip_comment();
            return true;
        }
        match self.peek() {
            None => true,
            Some('\n') => {
                self.bump();
                true
            }
            Some('\r') => {
                self.bump();
                if self.peek() == Some('\n') {
                    self.bump();
                }
                true
            }
            Some(_) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_string_forms_and_ignores_text_inside_other_multiline_strings() {
        let text = r#"name = "base\u0041"
description = 'literal \n "raw"'
developer_instructions = """
name = "wrong"
description = "wrong"
"""
"#;
        assert_eq!(
            parse_head(text),
            (Some("baseA".into()), Some(r#"literal \n "raw""#.into()))
        );
    }

    #[test]
    fn reads_multiline_strings_with_escapes_and_line_continuation() {
        let text = r#"name = """multi
line"""
description = """
first \
  second
"""
other = '''
name = "wrong"
'''
"#;
        assert_eq!(
            parse_head(text),
            (Some("multi\nline".into()), Some("first second\n".into()))
        );
    }

    #[test]
    fn a_head_cut_inside_developer_instructions_keeps_the_earlier_fields() {
        let text = "name = \"reviewer\"\ndescription = \"checks it\"\ndeveloper_instructions = \"\"\"\nname = \"wrong\"\ndescription = \"wrong\"";
        assert_eq!(
            parse_head(text),
            (Some("reviewer".into()), Some("checks it".into()))
        );
    }

    #[test]
    fn stops_at_the_first_table_and_handles_missing_name() {
        let text = "description = \"top\"\n[metadata]\nname = \"inside\"\n";
        assert_eq!(parse_head(text), (None, Some("top".into())));
    }
}
