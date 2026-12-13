//! Quoted UTF-8 tables and the text subset of Anki note exports.
//! See <https://docs.ankiweb.net/manual/importing/text-files> for file headers.
use super::{cloze, Card, Notes, TextFormat};
use std::collections::BTreeSet;
use std::iter::Peekable;
use std::str::Chars;

pub(super) fn anki_header(s: &str) -> bool {
    s.strip_prefix('#')
        .and_then(|s| s.split_once(':'))
        .is_some_and(|(name, _)| {
            matches!(
                name.trim().to_ascii_lowercase().as_str(),
                "separator"
                    | "html"
                    | "columns"
                    | "notetype"
                    | "tags"
                    | "deck"
                    | "tags column"
                    | "notetype column"
                    | "deck column"
                    | "guid column"
            )
        })
}

struct Table {
    separator: char,
    html: bool,
    anki: bool,
    metadata: BTreeSet<usize>,
    columns: Vec<String>,
}

impl Table {
    fn header(&mut self, line: &str) -> Result<(), String> {
        let Some((name, value)) = line[1..].split_once(':') else {
            return Ok(());
        };
        let key = name.trim().to_ascii_lowercase();
        match key.as_str() {
            "separator" => {
                self.separator = match value.to_ascii_lowercase().as_str() {
                    "comma" | "," => ',',
                    "semicolon" | ";" => ';',
                    "tab" | "\t" => '\t',
                    "space" | " " => ' ',
                    "pipe" | "|" => '|',
                    "colon" | ":" => ':',
                    _ => return Err(format!("unknown field separator {value:?}")),
                }
            }
            "html" => {
                self.html = match value.trim().to_ascii_lowercase().as_str() {
                    "true" => true,
                    "false" => false,
                    _ => return Err("expected #html:true or #html:false".into()),
                }
            }
            "guid column" | "notetype column" | "deck column" | "tags column" => {
                let index = value
                    .trim()
                    .parse::<usize>()
                    .ok()
                    .and_then(|n| n.checked_sub(1))
                    .ok_or_else(|| format!("expected a one-based index for {name}"))?;
                self.metadata.insert(index);
            }
            "columns" => self.columns = value.split(self.separator).map(str::to_owned).collect(),
            _ => {}
        }
        Ok(())
    }

    fn add(&self, line: usize, mut fields: Vec<String>, notes: &mut Notes) -> Result<(), String> {
        if self.metadata.iter().any(|&i| i >= fields.len())
            || (!self.columns.is_empty() && self.columns.len() != fields.len())
        {
            return Err(format!(
                "line {line}: column count does not match the file header"
            ));
        }
        let mut card = Card::default();
        let mut content = Vec::new();
        for (i, field) in fields.iter_mut().enumerate() {
            if self.metadata.contains(&i) {
                continue;
            }
            if self.html {
                *field = plain_text(field).map_err(|why| format!("line {line}: {why}"))?;
            }
            let value = field.trim();
            let key = self
                .columns
                .get(i)
                .map(|s| s.trim().to_ascii_lowercase())
                .unwrap_or_default();
            let optional = || (!value.is_empty()).then(|| value.to_owned());
            match key.as_str() {
                "hint" => card.hint = optional(),
                "source" => card.source = optional(),
                "explanation" | "extra" | "back extra" => card.explanation = optional(),
                "tags" | "guid" | "deck" | "notetype" | "note type" => (),
                _ => content.push(value),
            }
        }
        let Some(&first) = content.first() else {
            return Err(format!("line {line}: missing question field"));
        };
        if cloze(first) {
            if content.len() > 2 {
                return Err(format!("line {line}: too many cloze fields"));
            }
            let extra = card.explanation.or_else(|| {
                content
                    .get(1)
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string())
            });
            return notes.clozes(line, first, extra);
        }
        if content.len() != 2 {
            return Err(format!("line {line}: expected two columns for prompt and answer, found {}. Quote any field containing a separator",content.len()));
        }
        card.prompt = first.to_owned();
        card.answer = content[1].to_owned();
        notes.push(line, card)
    }
}

pub(super) fn parse(mut text: &str, format: TextFormat, notes: &mut Notes) -> Result<(), String> {
    let mut table = Table {
        separator: if format == TextFormat::Csv { ',' } else { '\t' },
        anki: format == TextFormat::Anki,
        html: false,
        metadata: BTreeSet::new(),
        columns: vec![],
    };
    let mut line = 1;
    if table.anki {
        while !text.is_empty() {
            let (first, rest) = text.split_once('\n').unwrap_or((text, ""));
            if first.starts_with('#') {
                table
                    .header(first)
                    .map_err(|e| format!("line {line}: {e}"))?;
            } else if !first.trim().is_empty() {
                break;
            }
            text = rest;
            line += 1;
        }
    }
    let mut chars = text.chars().peekable();
    while let Some(&first) = chars.peek() {
        if first == '\n' || table.anki && first == '#' {
            for c in chars.by_ref() {
                if c == '\n' {
                    break;
                }
            }
            line += 1;
            continue;
        }
        let start = line;
        let fields = row(&mut chars, table.separator, &mut line)?;
        if fields.len() == 1 && fields[0].trim().is_empty() {
            continue;
        }
        if !table.anki
            && notes.cards.is_empty()
            && table.columns.is_empty()
            && fields.len() >= 2
            && matches!(
                fields[0].trim().to_ascii_lowercase().as_str(),
                "front" | "prompt" | "question"
            )
            && matches!(
                fields[1].trim().to_ascii_lowercase().as_str(),
                "back" | "answer"
            )
        {
            table.columns = fields;
            continue;
        }
        table.add(start, fields, notes)?;
    }
    Ok(())
}

fn row(
    chars: &mut Peekable<Chars<'_>>,
    sep: char,
    line: &mut usize,
) -> Result<Vec<String>, String> {
    let mut fields = Vec::new();
    loop {
        let mut field = String::new();
        if chars.next_if_eq(&'"').is_some() {
            let start = *line;
            loop {
                match chars.next() {
                    Some('"') if chars.next_if_eq(&'"').is_some() => field.push('"'),
                    Some('"') => break,
                    Some(c) => {
                        *line += usize::from(c == '\n');
                        field.push(c);
                    }
                    None => return Err(format!("line {start}: unterminated quoted field")),
                }
            }
            if sep != ' ' {
                while chars.next_if_eq(&' ').is_some() {}
            }
        } else {
            while let Some(c) = chars.next_if(|&c| c != sep && c != '\n') {
                field.push(c);
            }
        }
        if fields.len() >= 1024 {
            return Err(format!("line {line}: too many columns"));
        }
        fields.push(field);
        match chars.next() {
            None => break,
            Some('\n') => {
                *line += 1;
                break;
            }
            Some(c) if c == sep => (),
            _ => {
                return Err(format!(
                    "line {line}: unexpected text after a closing quote"
                ))
            }
        }
    }
    Ok(fields)
}

// Convert basic formatting once. Imported content only ever enters text nodes.
fn plain_text(mut text: &str) -> Result<String, String> {
    if text.contains("[sound:") {
        return Err("replace audio with text before importing".into());
    }
    let mut out = String::new();
    while !text.is_empty() {
        if let Some(start) = text.strip_prefix('<') {
            if let Some(end) = start
                .find(['<', '>'])
                .filter(|&i| start.as_bytes()[i] == b'>' && !start.starts_with(char::is_whitespace))
            {
                let (tag, after) = (&start[..end], &start[end + 1..]);
                let name = tag
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .trim_matches('/')
                    .to_ascii_lowercase();
                match name.as_str() {
                    "br" | "div" | "p" | "li" | "hr" => {
                        if !out.is_empty() && !out.ends_with('\n') {
                            out.push('\n');
                        }
                    }
                    "b" | "i" | "a" | "s" | "em" | "strong" | "span" | "small" | "u" | "font"
                    | "pre" | "code" | "sub" | "sup" | "ul" | "ol" => (),
                    "img" | "audio" | "video" | "script" | "style" | "object" | "iframe" => {
                        return Err(format!(
                            "replace <{name}> content with text before importing"
                        ))
                    }
                    _ => {
                        out.push('<');
                        text = start;
                        continue;
                    }
                }
                text = after;
                continue;
            }
        }
        if let Some(start) = text.strip_prefix('&') {
            if let Some(end) = start.bytes().take(12).position(|c| c == b';') {
                let (name, after) = (&start[..end], &start[end + 1..]);
                let value = match name {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "nbsp" => Some(' '),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    _ => name
                        .strip_prefix("#x")
                        .and_then(|n| u32::from_str_radix(n, 16).ok())
                        .or_else(|| name.strip_prefix('#')?.parse().ok())
                        .and_then(char::from_u32),
                };
                if let Some(c) = value {
                    out.push(c);
                    text = after;
                    continue;
                }
            }
        }
        let c = text.chars().next().expect("nonempty");
        out.push(c);
        text = &text[c.len_utf8()..];
    }
    Ok(out)
}
