//! Text notes become editable recall items or timed drills. Parsing
//! completes before the course or a single new item can be written.
mod table;

use super::{Course, Format, Item};
use crate::graph::{Goal, Graph, Kind, Node, Provenance};
use serde::Deserialize;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum TextFormat {
    #[default]
    Auto,
    Pairs,
    Csv,
    Tsv,
    Markdown,
    Anki,
}

/// Apply the same grading rules to every row, including expanded cloze
/// groups. Preview, create and append all go through this parser.
#[derive(Clone, Copy, Default, Deserialize)]
#[serde(default)]
pub struct TextOptions {
    pub format: TextFormat,
    pub case_sensitive: bool,
    pub target_ms: Option<u32>,
}

impl TextFormat {
    fn detect(text: &str) -> Self {
        let first = text
            .lines()
            .map(str::trim)
            .find(|s| !s.is_empty())
            .unwrap_or_default();
        let quoted_separator = text.trim_start().strip_prefix('"').and_then(|rest| {
            let mut chars = rest.chars().peekable();
            while let Some(c) = chars.next() {
                if c == '"' && chars.next_if_eq(&'"').is_none() {
                    return chars.find(|c| *c != ' ');
                }
            }
            None
        });
        if table::anki_header(first) {
            Self::Anki
        } else if quoted_separator == Some(',') {
            Self::Csv
        } else if first.contains('\t') || quoted_separator == Some('\t') {
            // A mix of old-style tab and double-colon rows is legal.
            if !first.starts_with('"')
                && text
                    .lines()
                    .any(|l| !l.contains('\t') && l.contains("::") && !cloze(l))
            {
                Self::Pairs
            } else {
                Self::Tsv
            }
        } else if first.contains(" :: ") && !cloze(first) {
            Self::Pairs
        } else if first.starts_with("Q:")
            || first.starts_with("- Q:")
            || cloze(first)
            || first.starts_with('#')
                && text
                    .lines()
                    .any(|l| cloze(l) || l.trim_start_matches(['-', ' ']).starts_with("Q:"))
        {
            Self::Markdown
        } else if first.contains("::") {
            Self::Pairs
        } else if first.contains(',') {
            Self::Csv
        } else {
            Self::Pairs
        }
    }
}

#[derive(Default)]
struct Card {
    prompt: String,
    answer: String,
    hint: Option<String>,
    explanation: Option<String>,
    source: Option<String>,
}

#[derive(Default)]
struct Notes {
    cards: Vec<Card>,
    bytes: usize,
}

impl Notes {
    fn push(&mut self, line: usize, mut card: Card) -> Result<(), String> {
        card.prompt = card.prompt.trim().to_owned();
        card.answer = card.answer.trim().to_owned();
        if card.prompt.is_empty() || card.answer.is_empty() {
            return Err(format!("line {line} needs both a prompt and an answer"));
        }
        // A short cloze note can fan out into many almost-identical prompts.
        self.bytes += card.prompt.len()
            + card.answer.len()
            + card.hint.as_ref().map_or(0, String::len)
            + card.explanation.as_ref().map_or(0, String::len)
            + card.source.as_ref().map_or(0, String::len);
        if self.bytes > 32 * 1024 * 1024 || self.cards.len() >= 50_000 {
            return Err("split these notes into smaller sets (up to 50,000 questions and 32 MiB of expanded text)".into());
        }
        self.cards.push(card);
        Ok(())
    }

    fn pairs(&mut self, text: &str) -> Result<(), String> {
        for (index, line) in text.lines().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let (prompt, answer) = line
                .split_once('\t')
                .or_else(|| line.split_once(" :: "))
                .or_else(|| line.split_once("::"))
                .ok_or_else(|| {
                    format!(
                        "line {}: separate prompt and answer with :: or a tab",
                        index + 1
                    )
                })?;
            self.push(
                index + 1,
                Card {
                    prompt: prompt.into(),
                    answer: answer.into(),
                    ..Card::default()
                },
            )?;
        }
        Ok(())
    }

    fn markdown(&mut self, text: &str) -> Result<(), String> {
        let mut current: Option<(usize, Card, bool)> = None;
        for (i, raw) in text.lines().enumerate() {
            let line = i + 1;
            let trimmed = raw.trim();
            let content = trimmed.strip_prefix("- ").unwrap_or(trimmed);
            if trimmed.is_empty() {
                continue;
            }
            if let Some(answer) = content.strip_prefix("A:") {
                let (_, card, answered) = current
                    .as_mut()
                    .ok_or_else(|| format!("line {line}: A: needs a preceding Q:"))?;
                if *answered {
                    return Err(format!("line {line}: duplicate A:"));
                }
                card.answer = answer.trim().to_owned();
                *answered = true;
                continue;
            }
            if raw.starts_with([' ', '\t']) && !content.starts_with("Q:") && !cloze(content) {
                if let Some((_, card, answered)) = current.as_mut() {
                    let field = if *answered {
                        &mut card.answer
                    } else {
                        &mut card.prompt
                    };
                    field.push('\n');
                    field.push_str(raw.strip_prefix("  ").unwrap_or(raw));
                    continue;
                }
            }
            if let Some((start, card, _)) = current.take() {
                self.push(start, card)?;
            }
            if let Some(prompt) = content.strip_prefix("Q:") {
                current = Some((
                    line,
                    Card {
                        prompt: prompt.trim().into(),
                        ..Card::default()
                    },
                    false,
                ));
            } else if cloze(content) {
                self.clozes(line, content, None)?;
            } else if !content.starts_with('#') && content != "---" {
                return Err(format!(
                    "line {line}: expected Q: and A: lines, or a cloze note"
                ));
            }
        }
        if let Some((start, card, _)) = current {
            self.push(start, card)?;
        }
        Ok(())
    }

    fn clozes(&mut self, line: usize, text: &str, extra: Option<String>) -> Result<(), String> {
        let mut parts = Vec::new();
        let mut ids = BTreeSet::new();
        let mut rest = text;
        let invalid =
            || format!("line {line}: use non-nested {{{{c1::answer::optional hint}}}} deletions");
        while let Some(start) = cloze_start(rest) {
            let (body, tail) = rest[start + 3..].split_once("}}").ok_or_else(invalid)?;
            let (number, fields) = body.split_once("::").ok_or_else(invalid)?;
            let id = number
                .parse::<u32>()
                .ok()
                .filter(|n| *n > 0)
                .ok_or_else(invalid)?;
            let (answer, hint) = fields.split_once("::").unwrap_or((fields, ""));
            if answer.trim().is_empty() || body.contains("{{") || parts.len() >= 256 {
                return Err(invalid());
            }
            parts.push((&rest[..start], id, answer, hint.trim()));
            ids.insert(id);
            rest = tail;
        }
        for id in ids {
            let mut prompt = String::new();
            let mut answers = Vec::new();
            for &(before, current, answer, hint) in &parts {
                prompt.push_str(before);
                if current == id {
                    prompt.push('[');
                    prompt.push_str(if hint.is_empty() { "…" } else { hint });
                    prompt.push(']');
                    answers.push(answer.trim());
                } else {
                    prompt.push_str(answer);
                }
            }
            prompt.push_str(rest);
            if answers.len() > 1 {
                prompt.push_str("\nGive the missing parts in order, separated by a space.");
            }
            self.push(
                line,
                Card {
                    prompt,
                    answer: answers.join(" "),
                    explanation: extra.clone(),
                    ..Card::default()
                },
            )?;
        }
        Ok(())
    }
}

fn cloze_start(text: &str) -> Option<usize> {
    text.match_indices("{{c")
        .find(|(i, _)| text.as_bytes().get(*i + 3).is_some_and(u8::is_ascii_digit))
        .map(|(i, _)| i)
}
fn cloze(text: &str) -> bool {
    cloze_start(text).is_some()
}

impl Course {
    pub fn from_pairs(title: &str, text: &str) -> Result<Self, String> {
        Self::from_text(title, text, TextFormat::Auto)
    }

    pub fn from_text(title: &str, text: &str, format: TextFormat) -> Result<Self, String> {
        TextOptions {
            format,
            ..Default::default()
        }
        .course(title, text)
    }
}

impl TextOptions {
    pub fn course(self, title: &str, text: &str) -> Result<Course, String> {
        let Self {
            mut format,
            case_sensitive,
            target_ms,
        } = self;
        if target_ms.is_some_and(|ms| !(100..=60_000).contains(&ms)) {
            return Err("choose a target time of 100 to 60000 milliseconds".into());
        }
        let text = text
            .trim_start_matches('\u{feff}')
            .replace("\r\n", "\n")
            .replace('\r', "\n");
        if format == TextFormat::Auto {
            format = TextFormat::detect(&text);
        }
        let mut notes = Notes::default();
        match format {
            TextFormat::Pairs => notes.pairs(&text)?,
            TextFormat::Markdown => notes.markdown(&text)?,
            _ => table::parse(&text, format, &mut notes)?,
        }
        if notes.cards.is_empty() {
            return Err("no questions found in this text".into());
        }
        let mut nodes = Vec::new();
        let mut items = Vec::new();
        for card in notes.cards {
            let id = format!("q{}", items.len() + 1);
            nodes.push(Node {
                id: id.clone(),
                title: card.prompt.chars().take(60).collect(),
                kind: if target_ms.is_some() {
                    Kind::Tool
                } else {
                    Kind::Fact
                },
                probe: card.prompt.clone(),
                goals: vec![],
                relevance: 1.,
                cost_minutes: 1,
                provenance: Provenance::User,
                gradable: target_ms.is_some(),
                probe_answer: None,
                checkpoints: vec![],
            });
            items.push(Item {
                id: id.clone(),
                node: id,
                prompt: card.prompt,
                seconds: None,
                hint: card.hint,
                explanation: card.explanation,
                source: card.source,
                format: match target_ms {
                    Some(target_ms) => Format::Fluency {
                        answers: vec![card.answer],
                        target_ms,
                        case_sensitive,
                    },
                    None => Format::Recall {
                        answers: vec![card.answer],
                        case_sensitive,
                    },
                },
            });
        }
        let course = Course {
            graph: Graph {
                goal: Goal {
                    id: "custom".into(),
                    target: title.trim().into(),
                    deadline: None,
                    budget_hours: 1,
                },
                nodes,
                edges: vec![],
                state: Default::default(),
            },
            items,
            archived: false,
            description: None,
        };
        course.validate()?;
        Ok(course)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn import(text: &str) -> Vec<Item> {
        Course::from_pairs("Notes", text).unwrap().items
    }

    #[test]
    fn mixed_pairs_preserve_paths_and_the_first_separator() {
        let q = import("What does Vec::new() return? :: empty Vec\nreturn::Ok(())\n茶\ttea");
        assert_eq!(q.len(), 3);
        assert_eq!(q[0].prompt, "What does Vec::new() return?");
        assert!(q[1].check("ok(())").unwrap());
        assert!(q[2].check("tea").unwrap());
        assert_eq!(import("one\t1\ntwo :: 2").len(), 2);
    }

    #[test]
    fn quoted_tables_preserve_quotes_separators_empty_optionals_and_newlines() {
        let q=import("\u{feff}Question,Answer,Hint,Explanation,Source\r\n\"What, exactly,\nis \"\"tea\"\"?\",茶,,\"chá, second tone\",p.1\r\n\"3,4\",5,yes,,");
        assert_eq!(q.len(), 2);
        assert_eq!(q[0].prompt, "What, exactly,\nis \"tea\"?");
        assert_eq!(q[0].hint, None);
        assert_eq!(q[0].explanation.as_deref(), Some("chá, second tone"));
        assert_eq!(q[0].source.as_deref(), Some("p.1"));
        assert_eq!(q[1].prompt, "3,4");
        let q = import("front\tback\n\"one\ttwo\"\t\"a\nb\"\n");
        assert_eq!(q[0].prompt, "one\ttwo");
        assert_eq!(import("\"question\nline\",a")[0].prompt, "question\nline");
        assert_eq!(q[0].answer_key().unwrap(), "a\nb");
    }

    #[test]
    fn markdown_qa_and_cloze_groups_keep_the_answer_hidden() {
        let q=import("# Geography\n- Q: Capital of the UK?\n  A: London\n\nQ: Two lines\n  More\nA: One\n  Two\n\n{{c1::Paris::capital}} is in {{c2::France}} on the {{c1::Seine}}.");
        assert_eq!(q.len(), 4);
        assert_eq!(q[1].prompt, "Two lines\nMore");
        assert!(q[1].check("one two").unwrap());
        assert!(q[2]
            .prompt
            .starts_with("[capital] is in France on the […]."));
        assert!(q[2].check("Paris Seine").unwrap());
        assert_eq!(q[3].prompt, "Paris is in […] on the Seine.");
        assert!(q[3].check("France").unwrap());
    }

    #[test]
    fn anki_notes_skip_metadata_and_decode_html_as_plain_text_once() {
        let q=import("#separator:tab\n#html:true\n#guid column:1\n#deck column:2\n#notetype column:3\n#tags column:6\nx\tMy deck\tBasic\t<b>茶</b><br>or &amp; 咖啡？\t&#x8336;&nbsp;tea\texam\ny\tOther\tCloze\t{{c1::上海}} is a city\tA note\t\n");
        assert_eq!(q[0].prompt, "茶\nor & 咖啡？");
        assert!(q[0].check("茶 tea").unwrap());
        assert_eq!(q[1].explanation.as_deref(), Some("A note"));
        assert!(q[1].check("上海").unwrap());
        let q=import("#separator:Semicolon\n#html:true\n#columns:Front;Back;Tags\n\"x &lt; y &amp;lt;\";z;exam");
        assert_eq!(q[0].prompt, "x < y &lt;");
    }

    #[test]
    fn malformed_and_ambiguous_notes_are_rejected_before_writing() {
        for raw in [
            "",
            "missing",
            "a,b,c",
            "a,b\nc,\"unterminated",
            "front\tback\na\t\"x\"y",
            "Q: no answer",
            "{{c1::miss",
            "a {{c1::}}",
            "{{c1::a {{c2::b}}}}",
            "#separator:tab\n#tags column:4\na\tb\tc",
            "#separator:tab\n#html:true\nX\t<img src=x>",
            "#separator:pipe\nx|",
        ] {
            assert!(Course::from_pairs("test", raw).is_err(), "accepted {raw:?}");
        }
    }
}
