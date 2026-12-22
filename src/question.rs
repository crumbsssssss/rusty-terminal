//! Claude and Codex can ask you back. When an answer ends with "❓" question lines and numbered choices,
//! Velora turns them into a card like Claude Code's, with a page for each question: pick with ↑/↓, a number
//! or a click, and your answers go back in the same chat.

use ratatui::crossterm::event::KeyCode;
use ratatui::style::Color;

use crate::App;
use crate::ui::{ANSWER, BLUE};

/// What Claude and Codex are told about asking (added to the instruction in ask.rs).
pub(crate) const HOW_TO_ASK: &str = "If a choice from them would really help (which project to make, which way to go next), \
     you may end your answer with a question in exactly this form, with nothing after it:\n\
     ❓ The question?\n1. First choice — a few words about it\n2. Second choice — a few words about it\n\
     Use 2 to 4 short choices. If you need to know more things, put up to 4 such questions one after the other: each gets its own page. \
     Their terminal shows them as buttons, with a row to type their own answer, and all the answers come back to you as the next message. \
     Don't ask when you can just help.";

/// One page of the card.
#[derive(Debug, PartialEq)]
pub(crate) struct Question {
    pub(crate) text: String,
    pub(crate) options: Vec<(String, String)>, // (choice, a few words about it)
    pub(crate) selected: usize,                // the last row, one past the choices, is "Type something else"
    pub(crate) typed: String,                  // your own answer, typed on that last row
    pub(crate) answer: Option<String>,
}

/// The card: one page for each question.
#[derive(Debug, PartialEq)]
pub(crate) struct Card {
    pub(crate) pages: Vec<Question>,
    pub(crate) page: usize,
}

impl Card {
    pub(crate) fn now(&self) -> &Question {
        &self.pages[self.page]
    }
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

/// Looks for questions at the end of an answer. Returns where they start and the card.
pub(crate) fn find(lines: &[&str]) -> Option<(usize, Card)> {
    let (mut start, last) = find_last(lines)?;
    let mut pages = vec![last];
    while let Some((earlier, question)) = find_last(&lines[..start]) {
        start = earlier;
        pages.insert(0, question);
    }
    Some((start, Card { pages, page: 0 }))
}

/// The question these lines end with.
fn find_last(lines: &[&str]) -> Option<(usize, Question)> {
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
    Some((start - 1, Question { text, options, selected: 0, typed: String::new(), answer: None }))
}

impl App {
    /// After an answer: if it ends with a question, take it off the screen and show the card instead.
    pub(crate) fn find_question(&mut self) {
        let end = self.talk_end();
        let first = self.lines[..end].iter().rposition(|(_, color)| *color != ANSWER).map_or(0, |i| i + 1);
        let answer: Vec<&str> = self.lines[first..end].iter().map(|(line, _)| line.as_str()).collect();
        if let Some((start, card)) = find(&answer) {
            let mut keep = first + start;
            while keep > first && self.lines[keep - 1].0.trim().is_empty() {
                keep -= 1;
            }
            self.lines.drain(keep..end);
            self.answer_end = keep;
            self.question = Some(card);
        }
    }

    /// A key while the card is open: ↑/↓ or a number choose, ←/→ go to another page, Enter answers, Esc closes.
    pub(crate) fn question_key(&mut self, key: KeyCode) {
        let Some(card) = &mut self.question else { return };
        let last_page = card.pages.len() - 1;
        let question = &mut card.pages[card.page];
        let own = question.options.len(); // "Type something else"
        match key {
            KeyCode::Up => question.selected = question.selected.saturating_sub(1),
            KeyCode::Down | KeyCode::Tab => question.selected = (question.selected + 1).min(own),
            KeyCode::Left => card.page = card.page.saturating_sub(1),
            KeyCode::Right => card.page = (card.page + 1).min(last_page),
            KeyCode::Enter => self.answer_question(),
            KeyCode::Esc => {
                self.question = None;
                self.say("(closed: type ask and your answer whenever you like)", Color::DarkGray);
            }
            // On the last row, letters and numbers are your own answer.
            KeyCode::Char(c) if question.selected == own => question.typed.push(c),
            KeyCode::Backspace if question.selected == own => _ = question.typed.pop(),
            KeyCode::Char(c) if c.is_ascii_digit() && (1..=own + 1).contains(&(c as usize - '0' as usize)) => {
                question.selected = c as usize - '1' as usize;
                self.answer_question();
            }
            _ => {}
        }
    }

    /// Answers this page with the chosen row, then goes to the next page without an answer.
    /// After the last one, all the answers go to the one who asked, in the same chat.
    pub(crate) fn answer_question(&mut self) {
        let Some(card) = &mut self.question else { return };
        let question = &mut card.pages[card.page];
        let answer = question.options.get(question.selected).map_or(question.typed.trim(), |(label, _)| label).to_string();
        if answer.is_empty() {
            return; // "Type something else", and nothing is typed yet
        }
        question.answer = Some(answer);
        let count = card.pages.len();
        if let Some(next) = (1..count).map(|step| (card.page + step) % count).find(|page| card.pages[*page].answer.is_none()) {
            card.page = next;
            return;
        }
        let Some(card) = self.question.take() else { return };
        let answers: Vec<(String, String)> = card.pages.into_iter().map(|page| (page.text, page.answer.unwrap_or_default())).collect();
        let message = match answers.as_slice() {
            [(_, answer)] => format!("My answer: {answer}"),
            all => all.iter().fold("My answers:".to_string(), |text, (question, answer)| format!("{text}\n- {question} {answer}")),
        };
        for (question, answer) in answers {
            self.say(&if count == 1 { format!("❯ {answer}") } else { format!("❯ {question} {answer}") }, BLUE);
        }
        self.ask_who(self.asked, &message);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_question_at_the_end() {
        let answer = ["Nice work!", "", "❓ What do you want to build next?", "1. **Guessing game** — practise loops", "2) Todo list - practise structs", ""];
        let (start, card) = find(&answer).unwrap();
        let question = card.now();
        assert_eq!((start, card.pages.len()), (2, 1));
        assert_eq!(question.text, "What do you want to build next?");
        assert_eq!(question.options, [("Guessing game".into(), "practise loops".into()), ("Todo list".into(), "practise structs".into())]);
    }

    #[test]
    fn ignores_answers_without_a_question() {
        assert_eq!(find(&["Steps:", "1. Open main.rs", "2. Add a semicolon"]), None); // a list, but no ❓
        assert_eq!(find(&["❓ Which one?", "1. Only one"]), None); // one choice isn't a choice
        assert_eq!(find(&["❓ Which one?", "1. A", "2. B", "So that's it."]), None); // not at the end
    }

    #[test]
    fn more_questions_get_a_page_each() {
        let answer = ["Sure!", "❓ How big?", "1. Small", "2. Big", "", "❓ Which colour?", "1. Red", "2. Blue"];
        let (start, card) = find(&answer).unwrap();
        assert_eq!((start, card.pages.len(), card.now().text.as_str()), (1, 2, "How big?"));
        let mut app = App::new();
        app.question = Some(card);
        let now = |app: &App| app.question.as_ref().map(|card| (card.page, card.now().selected, card.now().typed.clone())).unwrap();
        app.question_key(KeyCode::Right);
        assert_eq!(now(&app).0, 1);
        app.question_key(KeyCode::Char('3')); // "Type something else": nothing typed yet, so it stays
        app.question_key(KeyCode::Enter);
        for c in "7 pinks".chars() {
            app.question_key(KeyCode::Char(c));
        }
        app.question_key(KeyCode::Backspace);
        assert_eq!(now(&app), (1, 2, "7 pink".into()));
        app.question_key(KeyCode::Enter); // now the first page, which has no answer yet
        assert_eq!(now(&app).0, 0);
        assert_eq!(app.question.as_ref().unwrap().pages[1].answer.as_deref(), Some("7 pink"));
    }
}
