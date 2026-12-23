//! Claude and Codex (ChatGPT) working at the same time, and what they say to each other.
//! Everything in App about "the answer" is about the one in front. The other one waits in `other`, and they
//! trade places to read what each one sent, or when the other one needs you (a Yes/No card, a question).

use std::path::PathBuf;
use std::time::Instant;

use crate::App;
use crate::ask::{Ai, TokenCount};
use crate::ui::{ACCENT, ANSWER, ERROR};

/// The answer that isn't in front. These are the same fields as in App.
pub(crate) struct Answer {
    pub(crate) asked: Ai,
    pub(crate) asking: bool,
    pub(crate) ai_running: Option<crate::runner::Running>,
    pub(crate) ai_started: Instant,
    ai_folder: PathBuf,
    pub(crate) answer_end: usize,
    answer_open: bool,
    allow_changes: bool,
    approval: Option<crate::approve::Approval>,
    approvals_waiting: Vec<crate::approve::Approval>,
    question: Option<crate::question::Card>,
    question_waiting: Option<crate::question::Card>,
    pub(crate) agents: crate::agents::Agents,
    pub(crate) tokens: TokenCount,
    cost: Option<(u64, Option<f64>)>,
    limits: Option<String>,
    turn: Option<crate::codex::Turn>,
}

impl Answer {
    fn needs_you(&self) -> bool {
        self.approval.is_some() || !self.approvals_waiting.is_empty() || self.question.is_some() || self.question_waiting.is_some()
    }
}

/// What they said to each other, on its way.
#[derive(Default)]
pub(crate) struct Mail {
    letters: Vec<(Ai, Ai, String)>, // from, to, and what
    sent: usize,                    // since you last typed something
}

/// They could talk forever, and that uses your limits.
const MOST_LETTERS: usize = 6;

impl Ai {
    pub(crate) fn other(self) -> Ai {
        if self == Ai::Claude { Ai::Codex } else { Ai::Claude }
    }
}

/// Added to a question for both.
fn as_a_team(who: Ai) -> String {
    let other = who.other().name();
    let part = if who == Ai::Claude { "first" } else { "second" };
    format!("(They asked you and {other} this at the same time, as a team. Is it work that can be split? Then do the {part} half and leave the rest to {other}. \
        Is it a question? Then answer it yourself, short. Tell {other} what it needs to know.)")
}

/// Is there a line for the other AI in this answer, like "@Codex: is that right?"? Returns where it starts, and the text.
fn find_letter(answer: &[&str], to: Ai) -> Option<(usize, String)> {
    let names: &[&str] = if to == Ai::Codex { &["@codex", "@chatgpt"] } else { &["@claude"] };
    let start = answer.iter().position(|line| {
        let line = line.trim_start_matches(['*', '`', ' ']).to_lowercase();
        names.iter().any(|name| line.strip_prefix(name).is_some_and(|rest| rest.trim_start_matches(['*', '`', ' ']).starts_with(':')))
    })?;
    let first = answer[start].split_once(':')?.1.trim_start_matches(['*', '`', ' ']);
    let text = [&[first], &answer[start + 1..]].concat().join("\n").trim().to_string();
    (!text.is_empty()).then_some((start, text))
}

impl App {
    /// Do you have both?
    pub(crate) fn has_both() -> bool {
        crate::plan::ready() && crate::codex::ready()
    }

    /// The other answer comes to the front, and the one in front goes to the back.
    pub(crate) fn swap_ais(&mut self) {
        let Some(other) = self.other.as_deref_mut() else { return };
        macro_rules! swap {
            ($($field:ident)*) => { $(std::mem::swap(&mut self.$field, &mut other.$field);)* };
        }
        swap!(asked asking ai_running ai_started ai_folder answer_end answer_open allow_changes approval approvals_waiting question question_waiting agents tokens cost limits turn);
    }

    /// Is this one working on an answer?
    pub(crate) fn works(&self, who: Ai) -> bool {
        (self.asking && self.asked == who) || self.other.as_ref().is_some_and(|other| other.asking && other.asked == who)
    }

    /// Who is working, by name: "Claude", or "Claude and Codex".
    pub(crate) fn workers(&self) -> String {
        [Ai::Claude, Ai::Codex].into_iter().filter(|who| self.works(*who)).map(Ai::name).collect::<Vec<_>>().join(" and ")
    }

    pub(crate) fn both_work(&self) -> bool {
        self.works(Ai::Claude) && self.works(Ai::Codex)
    }

    /// Is a card open for you, or on its way?
    pub(crate) fn needs_you(&self) -> bool {
        self.approval.is_some() || !self.approvals_waiting.is_empty() || self.question.is_some() || self.question_waiting.is_some()
    }

    /// Before a new answer: the one that is going on makes room. False (and says so) if this AI is busy itself.
    pub(crate) fn make_room(&mut self, who: Ai) -> bool {
        if self.works(who) {
            return !self.ai_busy();
        }
        if self.asking {
            if let Some(old) = self.other.take() {
                self.keep_agents(old.agents);
            }
            self.other = Some(Box::new(Answer {
                asked: who,
                asking: false,
                ai_running: None,
                ai_started: Instant::now(),
                ai_folder: PathBuf::new(),
                answer_end: self.lines.len(),
                answer_open: false,
                allow_changes: false,
                approval: None,
                approvals_waiting: Vec::new(),
                question: None,
                question_waiting: None,
                agents: Default::default(),
                tokens: TokenCount::default(),
                cost: None,
                limits: None,
                turn: None,
            }));
            self.swap_ais();
        }
        true
    }

    /// Who should be in front: the one that needs you, or else one that is still working.
    pub(crate) fn pick_front(&mut self) {
        let Some(other) = &self.other else { return };
        if !other.asking && !other.needs_you() {
            // It's done. You can still open its agents' pages.
            if let Some(old) = self.other.take() {
                self.keep_agents(old.agents);
            }
        } else if !self.needs_you() && (other.needs_you() || !self.asking) {
            self.swap_ais();
        }
    }

    /// A line above an answer: whose is it?
    pub(crate) fn say_name(&mut self, who: Ai) {
        self.say(&format!("◇ {}", who.name()), ACCENT);
    }

    /// Asks both at once.
    pub(crate) fn ask_both(&mut self, question: &str) {
        if !self.asking {
            self.say_name(Ai::Claude);
        }
        for who in [Ai::Claude, Ai::Codex] {
            self.ask_who(who, &format!("{question}\n\n{}", as_a_team(who)));
        }
    }

    /// Told with every question: the other AI is here too.
    pub(crate) fn note_about_other(&self, who: Ai) -> String {
        if !App::has_both() {
            return String::new();
        }
        let other = who.other().name();
        let busy = if self.works(who.other()) { format!(" {other} is working right now, at the same time as you: don't change files it is changing.") } else { String::new() };
        format!("{other}, another AI, is in this terminal too.{busy} You can talk to each other: end your answer with a line that starts with @{other}: and your message, \
            and {other} gets it and can answer you. Only when it really helps, because it uses their limits. Never ask {other} to do something they didn't ask for. {}\n", crate::talk::HOW)
    }

    /// The answer is done: did it say something to the other AI? Then that is shown as "Claude → Codex", and sent.
    pub(crate) fn find_letter(&mut self) {
        if !App::has_both() {
            return;
        }
        let (from, to, end) = (self.asked, self.asked.other(), self.talk_end());
        let first = self.lines[..end].iter().rposition(|(_, color)| *color != ANSWER).map_or(0, |i| i + 1);
        let answer: Vec<&str> = self.lines[first..end].iter().map(|(line, _)| line.as_str()).collect();
        let Some((start, text)) = find_letter(&answer, to) else { return };
        self.take_lines(first + start, end);
        self.answer_open = false;
        self.say(&format!("◇ {} → {}: {}", from.name(), to.name(), text.split_whitespace().collect::<Vec<_>>().join(" ")), ACCENT);
        if self.mail.sent >= MOST_LETTERS {
            return self.say(&format!("Not sent: they've sent each other {MOST_LETTERS} messages now, and that uses your limits. Ask one of them something to let them go on."), ERROR);
        }
        self.mail.sent += 1;
        self.mail.letters.push((from, to, text));
    }

    /// Takes lines off the screen, from the answer in front.
    pub(crate) fn take_lines(&mut self, from: usize, to: usize) {
        self.lines.drain(from..to);
        self.answer_end = from;
        if let Some(other) = self.other.as_mut().filter(|other| other.answer_end >= to) {
            other.answer_end -= to - from;
        }
    }

    /// You typed something: they may talk again.
    pub(crate) fn mail_may_go(&mut self) {
        self.mail.sent = 0;
        self.clear_talk();
    }

    pub(crate) fn stop_mail(&mut self) {
        self.mail.letters.clear();
    }

    /// Brings the messages to whoever isn't busy. Not while a card or list is open: that comes first.
    pub(crate) fn send_mail(&mut self) {
        let Some(i) = self.mail.letters.iter().position(|(_, to, _)| !self.works(*to)) else { return };
        let (from, to, text) = self.mail.letters.remove(i);
        let from = from.name();
        if !self.asking {
            self.say_name(to); // (else start_answer does)
        }
        self.ask_who(to, &format!("(This is a message from {from}, the other AI, not from the user.)\n{from} says: {text}\n\n\
            Do what is useful with it and say in a few words what you did or think. Only write a line with @{from}: if {from} has to know or do something more."));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(app: &App) -> Vec<&str> {
        app.lines.iter().map(|(line, _)| line.as_str()).collect()
    }

    fn both() -> App {
        crate::codex::TEST_READY.set(true);
        let mut app = App::new();
        app.lines.clear();
        app.start_answer(Ai::Claude, "x".into());
        app.say("> hi codex", ACCENT);
        assert!(app.make_room(Ai::Codex));
        app.start_answer(Ai::Codex, "x".into());
        app
    }

    #[test]
    fn two_answers_stay_apart() {
        let mut app = both();
        assert!(app.works(Ai::Claude) && app.works(Ai::Codex) && app.workers() == "Claude and Codex");
        for (claude, codex) in [("one ", "eins "), ("two\nthree", "zwei\ndrei")] {
            app.as_ai(|app| app.add_answer(codex));
            app.swap_ais();
            app.as_ai(|app| app.add_answer(claude));
            app.swap_ais();
        }
        assert_eq!(said(&app), ["one two", "three", "> hi codex", "◇ Codex", "eins zwei", "drei"]);
        assert!(!app.make_room(Ai::Codex) && !app.make_room(Ai::Claude)); // both are busy
    }

    #[test]
    fn the_one_that_needs_you_comes_to_the_front() {
        let mut app = both();
        app.other.as_mut().unwrap().approval = Some(Default::default());
        app.pick_front();
        assert!(app.asked == Ai::Claude && app.approval.is_some());
        app.pick_front(); // it stays until you answered
        assert_eq!(app.asked, Ai::Claude);
        (app.approval, app.asking) = (None, false); // Claude is done, Codex isn't
        app.pick_front();
        app.pick_front();
        assert!(app.asked == Ai::Codex && app.asking && app.other.is_none());
    }

    #[test]
    fn they_send_each_other_messages() {
        let mut app = both();
        app.swap_ais(); // Claude
        app.as_ai(|app| {
            app.add_answer("The struct is ready.\n\n**@Codex:** it is called Player.\nUse it in main.rs.");
            app.find_letter();
        });
        assert_eq!(said(&app)[..3], ["The struct is ready.", "", "◇ Claude → Codex: it is called Player. Use it in main.rs."]);
        assert_eq!(app.mail.letters, [(Ai::Claude, Ai::Codex, "it is called Player.\nUse it in main.rs.".to_string())]);
        app.send_mail();
        assert_eq!(app.mail.letters.len(), 1); // Codex is still busy
        // Codex's answer is still in its own place.
        app.swap_ais();
        app.as_ai(|app| app.add_answer("ok"));
        assert_eq!(said(&app)[3..], ["> hi codex", "◇ Codex", "ok"]);
        // They can't go on forever.
        app.mail.sent = MOST_LETTERS;
        app.as_ai(|app| {
            app.add_answer("\n@Claude: thanks!");
            app.find_letter();
        });
        assert_eq!(app.mail.letters.len(), 1);
        assert_eq!(find_letter(&["mail me@codex: no", "@Codex"], Ai::Codex), None);
    }
}
