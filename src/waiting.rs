//! Messages you send while Claude or Codex is still busy. They wait in a line above the input box and go when the
//! answer is done, all at once. "send now" stops the answer and sends that one right away; the rest keeps waiting.

use ratatui::style::{Color, Stylize};
use ratatui::text::{Line, Span};

use crate::App;
use crate::ask::Ai;
use crate::ui::{ACCENT, BLUE, Click, DIM, TEXT};

#[derive(Default)]
pub(crate) struct Waiting {
    messages: Vec<(Ai, String)>, // who it's for, and what you typed
    send: Option<usize>,         // how many of the first ones go as soon as nobody is busy. None: they wait for you
}

/// Only this many are shown; the rest is counted.
const SHOWN: usize = 5;

/// What you typed, without what `agents` adds to it.
fn typed(text: &str) -> &str {
    text.strip_suffix(crate::agents::USE_AGENTS).unwrap_or(text).trim_end()
}

impl Waiting {
    pub(crate) fn is_empty(&self) -> bool {
        self.messages.is_empty()
    }

    /// The answer is done. If it was stopped or failed, the messages wait until you send them.
    pub(crate) fn answer_done(&mut self, well: bool) {
        if self.send != Some(1) { // (1: it was stopped by "send now")
            self.send = well.then_some(usize::MAX);
        }
    }

    /// You stopped the answer yourself.
    pub(crate) fn pause(&mut self) {
        self.send = None;
    }

    pub(crate) fn remove(&mut self, i: usize) {
        if i < self.messages.len() {
            self.messages.remove(i);
        }
    }

    /// The next ones to send together: the first ones for an AI that isn't busy.
    fn take(&mut self, busy: &[Ai]) -> Option<(Ai, Vec<String>)> {
        let most = self.send?;
        let start = self.messages.iter().take(most).position(|(ai, _)| !busy.contains(ai))?;
        let who = self.messages[start].0;
        let count = self.messages[start..].iter().take(most).take_while(|(ai, _)| *ai == who).count();
        if most == 1 {
            self.send = None;
        }
        Some((who, self.messages.drain(start..start + count).map(|(_, text)| text).collect()))
    }

    /// Who the first one is for.
    pub(crate) fn next_for(&self) -> Option<Ai> {
        self.messages.first().map(|(ai, _)| *ai)
    }

    /// The lines to show, and what can be clicked in each: (line number, word, click).
    pub(crate) fn lines(&self, busy: Option<Ai>, width: usize) -> (Vec<Line<'static>>, Vec<(usize, &'static str, Click)>) {
        let count = self.messages.len();
        if count == 0 {
            return Default::default();
        }
        let plural = if count == 1 { "message waits" } else { "messages wait" };
        let when = match busy {
            Some(ai) => format!("until {} is done", ai.name()),
            None => "for you (you stopped, or it went wrong)".into(),
        };
        let (mut lines, mut clicks) = (vec![Line::from(""), Line::from(format!("  {count} {plural} {when}")).fg(ACCENT)], Vec::new());
        for (i, (ai, text)) in self.messages.iter().take(SHOWN).enumerate() {
            clicks.push((lines.len(), "send now", Click::SendNow(i)));
            clicks.push((lines.len(), "remove", Click::Unsend(i)));
            let other = if busy.is_some_and(|busy| busy != *ai) { format!("(to {}) ", ai.name()) } else { String::new() };
            let mut text = format!("{other}{}", typed(text).split_whitespace().collect::<Vec<_>>().join(" "));
            if Span::from(text.as_str()).width() > width.saturating_sub(26) {
                while Span::from(text.as_str()).width() > width.saturating_sub(27) && text.pop().is_some() {}
                text.push('…');
            }
            lines.push(Line::from(vec![
                Span::from("  "),
                Span::from("send now").fg(BLUE).underlined(),
                Span::from(" · ").fg(DIM),
                Span::from("remove").fg(BLUE).underlined(),
                Span::from("   "),
                Span::from(text).fg(TEXT),
            ]));
        }
        if count > SHOWN {
            lines.push(Line::from(format!("  … and {} more", count - SHOWN)).fg(DIM));
        }
        (lines, clicks)
    }
}

impl App {
    /// The AI is busy: this message goes when it's done.
    pub(crate) fn wait_in_line(&mut self, who: Ai, text: &str) {
        self.waiting_messages.messages.push((who, text.to_string()));
        self.scroll = 0; // so you see it
    }

    /// Sends waiting message `i` right away. The answer that is going on stops, like with Esc twice.
    pub(crate) fn send_now(&mut self, i: usize) {
        if i >= self.waiting_messages.messages.len() {
            return;
        }
        let message = self.waiting_messages.messages.remove(i);
        let who = message.0;
        self.waiting_messages.messages.insert(0, message);
        if self.works(who) {
            if self.asked != who {
                self.swap_ais();
            }
            self.stop_ai("(stopped, to send your message now)");
        }
        self.waiting_messages.send = Some(1);
    }

    /// Sends what may go now. Not while a card or list is open: that comes first.
    pub(crate) fn send_waiting(&mut self) {
        let open = self.picker.is_some() || self.question.is_some() || self.question_waiting.is_some() || self.approval.is_some();
        if open {
            return;
        }
        let busy: Vec<Ai> = [Ai::Claude, Ai::Codex].into_iter().filter(|who| self.works(*who)).collect();
        if let Some((who, messages)) = self.waiting_messages.take(&busy) {
            self.scroll = 0;
            messages.iter().for_each(|text| self.say(&format!("> {}", typed(text)), Color::Gray));
            self.ask_who(who, &messages.join("\n\n"));
        } else {
            self.send_mail();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_wait_and_go_together() {
        let mut line = Waiting::default();
        let add = |line: &mut Waiting, ai: Ai, text: &str| line.messages.push((ai, text.to_string()));
        add(&mut line, Ai::Claude, "one");
        add(&mut line, Ai::Claude, "two");
        add(&mut line, Ai::Codex, "three");
        assert_eq!(line.take(&[]), None); // nobody said they may go
        line.answer_done(true);
        assert_eq!(line.take(&[]), Some((Ai::Claude, vec!["one".into(), "two".into()])));
        assert_eq!(line.take(&[Ai::Claude, Ai::Codex]), None); // Codex is busy
        line.answer_done(false); // that one failed: they wait for you
        assert_eq!(line.take(&[]), None);
        line.answer_done(true);
        assert_eq!(line.take(&[Ai::Claude]), Some((Ai::Codex, vec!["three".into()])));
        assert!(line.is_empty());
    }

    #[test]
    fn send_now_sends_only_that_one() {
        let mut app = App::new();
        app.asking = true;
        for text in ["one", "two", "three"] {
            app.ask_who(Ai::Claude, text); // busy, so it waits
        }
        app.send_now(1);
        app.waiting_messages.answer_done(false); // the stopped answer ends
        assert_eq!(app.waiting_messages.take(&[]), Some((Ai::Claude, vec!["two".into()])));
        let (lines, clicks) = app.waiting_messages.lines(Some(Ai::Claude), 40);
        assert_eq!(lines[2].to_string(), "  send now · remove   one");
        assert_eq!(clicks.len(), 4);
        app.waiting_messages.remove(0);
        app.waiting_messages.remove(9);
        assert_eq!(app.waiting_messages.messages, [(Ai::Claude, "three".to_string())]);
        // A long one is cut to fit.
        app.wait_in_line(Ai::Codex, &"word ".repeat(50));
        assert!(app.waiting_messages.lines(Some(Ai::Claude), 60).0[3].width() <= 60);
    }
}
