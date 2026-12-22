//! Claude can ask you back. When an answer ends with a "❓" question line and numbered choices,
//! Velora turns it into a card like Claude Code's: pick with ↑/↓, a number or a click, and your
//! pick goes back to Claude in the same chat.

use ratatui::crossterm::event::KeyCode;
use ratatui::style::Color;

use crate::App;
use crate::ui::{ANSWER, BLUE};

/// What Claude is told about asking (added to its instruction in ask.rs).
pub(crate) const HOW_TO_ASK: &str = "If a choice from them would really help (which project to make, which way to go next), \
     you may end your answer with ONE question in exactly this form, with nothing after it:\n\
     ❓ The question?\n1. First choice — a few words about it\n2. Second choice — a few words about it\n\
     Use 2 to 4 short choices. Their terminal shows it as buttons and their pick comes back to you as the next message. \
     Don't ask when you can just help.";

#[derive(Debug, PartialEq)]
pub(crate) struct Question {
    pub(crate) text: String,
    pub(crate) options: Vec<(String, String)>, // (choice, a few words about it)
    pub(crate) selected: usize,                // the last row, one past the choices, is "Type something else"
}

/// "2. Todo list — practise structs" -> ("Todo list", "practise structs"). None if it isn't a choice.
fn option(line: &str) -> Option<(String, String)> {
    let line = line.trim();
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    let rest = line[digits..].strip_prefix(['.', ')'])?.trim();
    if digits == 0 || rest.is_empty() {
        return None;
    }
    let (label, about) = rest.split_once(" — ").or_else(|| rest.split_once(" - ")).unwrap_or((rest, ""));
    Some((label.replace("**", "").trim().to_string(), about.trim().to_string()))
}

/// Looks for a question at the end of an answer. Returns where it starts and the question.
pub(crate) fn find(lines: &[&str]) -> Option<(usize, Question)> {
    let mut end = lines.len();
    while end > 0 && lines[end - 1].trim().is_empty() {
        end -= 1; // skip blank lines at the end
    }
    let mut start = end;
    while start > 0 && option(lines[start - 1]).is_some() {
        start -= 1;
    }
    let count = end - start;
    let text = lines.get(start.checked_sub(1)?)?.trim().strip_prefix('❓')?.trim().replace("**", "");
    if !(2..=6).contains(&count) || text.is_empty() {
        return None;
    }
    let options = lines[start..end].iter().filter_map(|line| option(line)).collect();
    Some((start - 1, Question { text, options, selected: 0 }))
}

impl App {
    /// After an answer: if it ends with a question, take it off the screen and show the card instead.
    pub(crate) fn find_question(&mut self) {
        let first = self.lines.iter().rposition(|(_, color)| *color != ANSWER).map_or(0, |i| i + 1);
        let answer: Vec<&str> = self.lines[first..].iter().map(|(line, _)| line.as_str()).collect();
        if let Some((start, question)) = find(&answer) {
            self.lines.truncate(first + start);
            while self.lines.last().is_some_and(|(line, color)| *color == ANSWER && line.trim().is_empty()) {
                self.lines.pop();
            }
            self.question = Some(question);
        }
    }

    /// A key while the card is open: ↑/↓ or a number choose, Enter sends, Esc closes.
    pub(crate) fn question_key(&mut self, key: KeyCode) {
        let Some(mut question) = self.question.take() else { return };
        let last = question.options.len(); // "Type something else"
        match key {
            KeyCode::Up => question.selected = question.selected.saturating_sub(1),
            KeyCode::Down | KeyCode::Tab => question.selected = (question.selected + 1).min(last),
            KeyCode::Char(c) if c.is_ascii_digit() && (1..=last + 1).contains(&(c as usize - '0' as usize)) => {
                question.selected = c as usize - '1' as usize;
                return self.answer_question(question);
            }
            KeyCode::Enter => return self.answer_question(question),
            KeyCode::Esc => return self.say("(closed: type ask and your answer whenever you like)", Color::DarkGray),
            _ => {}
        }
        self.question = Some(question); // still choosing
    }

    /// Sends the pick to Claude in the same chat, or lets you type your own answer.
    pub(crate) fn answer_question(&mut self, question: Question) {
        match question.options.get(question.selected) {
            Some((label, _)) => {
                self.say(&format!("❯ {label}"), BLUE);
                self.ask_who(self.asked, &format!("I pick: {label}")); // the one who asked
            }
            None => {
                self.say(&question.text, BLUE);
                self.set_input(if self.mode.is_ai() { String::new() } else { format!("ask{} ", self.asked.name().to_lowercase()) }); // your own answer goes to Claude like any ask
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_question_at_the_end() {
        let answer = ["Nice work!", "", "❓ What do you want to build next?", "1. **Guessing game** — practise loops", "2) Todo list - practise structs", ""];
        let (start, question) = find(&answer).unwrap();
        assert_eq!(start, 2);
        assert_eq!(question.text, "What do you want to build next?");
        assert_eq!(question.options, [("Guessing game".into(), "practise loops".into()), ("Todo list".into(), "practise structs".into())]);
    }

    #[test]
    fn ignores_answers_without_a_question() {
        assert_eq!(find(&["Steps:", "1. Open main.rs", "2. Add a semicolon"]), None); // a list, but no ❓
        assert_eq!(find(&["❓ Which one?", "1. Only one"]), None); // one choice isn't a choice
        assert_eq!(find(&["❓ Which one?", "1. A", "2. B", "So that's it."]), None); // not at the end
    }
}
