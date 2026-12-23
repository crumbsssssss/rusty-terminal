//! Messages you send while Claude or Codex is still busy. They wait in a line above the input box and go when the
//! answer is done, all at once. "send now" stops the answer and sends that one right away; the rest keeps waiting.

use ratatui::style::{Color, Stylize};
use ratatui::text::{Line, Span};

use crate::App;
use crate::ask::Ai;
use crate::ui::{ACCENT, BLUE, Click, DIM, TEXT, ai_colour};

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

    /// The next ones to send together: all the ones for the first AI that isn't busy.
    fn take(&mut self, busy: &[Ai]) -> Option<(Ai, Vec<String>)> {
        let most = self.send?;
        let start = self.messages.iter().take(most).position(|(ai, _)| !busy.contains(ai))?;
        let who = self.messages[start].0;
        if most == 1 {
            self.send = None;
            return Some((who, vec![self.messages.remove(start).1]));
        }
        let (now, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.messages).into_iter().partition(|(ai, _)| *ai == who);
        self.messages = later;
        Some((who, now.into_iter().map(|(_, text)| text).collect()))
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
        let mixed = self.messages.iter().any(|(ai, _)| *ai != self.messages[0].0); // for Claude and for Codex: say which
        let when = match busy {
            Some(_) if mixed => "until they're done".into(),
            Some(ai) => format!("until {} is done", ai.name()),
            None => "for you (you stopped, or it went wrong)".into(),
        };
        let (mut lines, mut clicks) = (vec![Line::from(""), Line::from(format!("  {count} {plural} {when}")).fg(ACCENT)], Vec::new());
        for (i, (ai, text)) in self.messages.iter().take(SHOWN).enumerate() {
            clicks.push((lines.len(), "send now", Click::SendNow(i)));
            clicks.push((lines.len(), "remove", Click::Unsend(i)));
            let name = if mixed { format!("{:<8}", ai.name()) } else { String::new() };
            let mut text = typed(text).split_whitespace().collect::<Vec<_>>().join(" ");
            let room = width.saturating_sub(26 + name.len());
            if Span::from(text.as_str()).width() > room {
                while Span::from(text.as_str()).width() > room.saturating_sub(1) && text.pop().is_some() {}
                text.push('…');
            }
            lines.push(Line::from(vec![
                Span::from("  "),
                Span::from("send now").fg(BLUE).underlined(),
                Span::from(" · ").fg(DIM),
                Span::from("remove").fg(BLUE).underlined(),
                Span::from("   "),
                Span::from(name).fg(ai_colour(*ai)).bold(),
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

    /// Who this line goes to if you press Enter now, because they're still working. Nobody: it's a command, or a new question.
    pub(crate) fn listeners(&self, line: &str) -> Vec<Ai> {
        let line = line.trim();
        let who: Vec<Ai> = [Ai::Claude, Ai::Codex].into_iter().filter(|ai| self.works(*ai)).collect();
        if self.running.is_some() || who.is_empty() || line.is_empty() {
            Vec::new()
        } else if self.mode.is_ai() {
            // In claude and codex mode every line is for that AI (but these).
            if self.works(self.ai()) && !["undo", "redo", "agents"].contains(&line) { vec![self.ai()] } else { Vec::new() }
        } else if crate::languages::of(self.language).is_some_and(|language| crate::languages::is_code(language, line)) {
            Vec::new()
        } else if self.language == crate::Mode::Python && crate::python::is_code(line, &self.python_names) && !crate::python::sentence(line, &self.python_names) {
            Vec::new()
        } else if self.language == crate::Mode::Python && crate::python::sentence(line, &self.python_names) || crate::community::is_talk(line) {
            who
        } else {
            Vec::new()
        }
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
    fn just_words_go_to_whoever_works() {
        crate::codex::TEST_READY.set(true);
        let mut app = App::new();
        app.mode = crate::Mode::Rust;
        assert!(app.listeners("cmon clankers").is_empty()); // nobody works: it's a command
        (app.asking, app.asked) = (true, Ai::Claude);
        for talk in ["cmon clankers", "no", "yes please", "make it blue", "run it again", "test it", "add a button to it", "why is it so slow?", "remove the old button", "what's the score", "help me with the loop", "explain how the loop works", "if you can, make it bigger", "hey, stop that", "5.5 is better", "clear the board first"] {
            assert_eq!(app.listeners(talk), [Ai::Claude], "{talk}");
        }
        for command in ["", "ls", "dir", "run", "run 5", "run -- 5 more things", "add rand", "add serde --features derive", "git add the file", "cargo run", "cd my old folder", "theme dark", "clear", "help", "undo", "note use a map here", "ask why is it slow", "copy main.rs old.rs", ".\\game.exe please do", "$x", "Get-Date", "explain E0382"] {
            assert!(app.listeners(command).is_empty(), "{command}");
        }
        app.language = crate::Mode::Python;
        assert!(app.listeners("from math import pi").is_empty() && app.listeners("print(5)").is_empty() && app.listeners("x = 5").is_empty());
        assert_eq!(app.listeners("not like that please"), [Ai::Claude]);
        app.language = crate::Mode::Rust;
        // Both work: both get it, and you see which one it's for.
        app.make_room(Ai::Codex);
        app.asking = true;
        assert_eq!(app.listeners("make it blue"), [Ai::Claude, Ai::Codex]);
        for text in ["make it blue", "no"] {
            app.listeners(text).into_iter().for_each(|who| app.wait_in_line(who, text));
        }
        let (lines, _) = app.waiting_messages.lines(Some(Ai::Claude), 60);
        assert_eq!(lines[1].to_string(), "  4 messages wait until they're done");
        assert_eq!([lines[2].to_string(), lines[3].to_string()], ["  send now · remove   Claude  make it blue", "  send now · remove   Codex   make it blue"]);
        app.waiting_messages.answer_done(true);
        assert_eq!(app.waiting_messages.take(&[Ai::Codex]), Some((Ai::Claude, vec!["make it blue".into(), "no".into()]))); // all of Claude's, together
    }

    #[test]
    fn send_now_sends_only_that_one() {
        let mut app = App::new();
        (app.asking, app.asked) = (true, Ai::Claude);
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
