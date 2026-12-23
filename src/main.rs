// Velora Terminal: a small Rust-flavoured terminal app (a TUI) with
// cargo shortcuts, and /claude to jump into Claude Code and back.
//
// Files: main.rs (the app and its key loop), ui.rs (how it looks), commands.rs (what commands do),
// runner.rs (runs a program in the background so the screen stays live), ask.rs (asking Claude).

mod ask;
mod codex;
mod commands;
mod community;
mod logo;
mod mytheme;
mod os;
mod runner;
mod scan;
mod select;
mod agents;
mod approve;
mod plan;
mod languages;
mod python;
mod python_words;
mod question;
mod remote;
mod setup;
mod talk;
mod together;
#[cfg(windows)]
mod taskbar;
/// Only Windows needs help with its taskbar button.
#[cfg(not(windows))]
mod taskbar {
    pub(crate) fn apply(_icon: &std::path::Path) {}
    pub(crate) fn restore() {}
}
mod undo;
mod update;
mod waiting;
mod ui;

use std::io;
use std::process::Command;
use std::time::{Duration, Instant};

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::style::Color;

use crate::ask::{Picker, TokenCount, load_settings, settings_path};
use crate::commands::{closest, parse};
use crate::runner::{Problems, Running};
use crate::ui::{ACCENT, ERROR};

/// What you type is a command (for the language you are in), or a question for Claude or Codex. Shift+Tab goes round.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    Rust,
    Python,
    JavaScript,
    Java,
    CSharp,
    Cpp,
    Claude,
    Codex,
}

impl Mode {
    fn name(self) -> &'static str {
        match self {
            Mode::Rust => "rust",
            Mode::Python => "python",
            Mode::JavaScript => "javascript",
            Mode::Java => "java",
            Mode::CSharp => "c#",
            Mode::Cpp => "c++",
            Mode::Claude => "claude",
            Mode::Codex => "codex",
        }
    }

    /// The mode Shift+Tab goes to: the next one you have.
    fn next(self) -> Mode {
        match self {
            Mode::Rust => Mode::Python,
            Mode::Python => Mode::JavaScript,
            Mode::JavaScript => Mode::Java,
            Mode::Java => Mode::CSharp,
            Mode::CSharp => Mode::Cpp,
            Mode::Cpp if plan::ready() || plan::app() => Mode::Claude,
            Mode::Cpp | Mode::Claude if codex::ready() => Mode::Codex,
            _ => Mode::Rust,
        }
    }

    /// Claude and codex mode: every line is a question.
    fn is_ai(self) -> bool {
        matches!(self, Mode::Claude | Mode::Codex)
    }
}

struct App {
    lines: Vec<(String, Color)>, // everything shown on screen, also the log Claude reads
    input: String,
    cursor: usize, // where the cursor is in `input`, counted in characters
    input_selected: bool, // Ctrl+A selected all of `input`
    search: Option<(String, usize)>, // Ctrl+R: what you typed to search for, and how many older matches to skip
    theme: String, // the colour theme (see THEMES in ui.rs), saved in theme.txt
    logo_at: Option<(u16, u16)>,    // where the header wants the logo picture (none if hidden)
    logo_drawn: Option<(u16, u16)>, // where it was last drawn
    logo_dirty: bool,               // the picture must be drawn again (new theme, resize, back from Claude)
    logo_cache: (String, String),
    logo_pixels: usize,             // the logo picture's size: as tall as the 3 header lines
    logo_columns: u16,              // the columns it covers, plus one space before the text   // (theme, its sixel picture), so it is made once per theme
    cursor_spot: (u16, u16),        // where the input cursor is, to put it back after the picture
    list_area: Option<ratatui::layout::Rect>, // the command list on screen, for the mouse wheel
    clickable: Vec<(ratatui::layout::Rect, crate::ui::Click)>, // where each clickable thing was drawn
    drag: Option<select::Drag>, // text being dragged over with the mouse, to copy it
    waiting: Vec<Event>,        // events read too early, while collecting pasted text
    copied: Option<(usize, std::time::Instant)>, // how many characters were copied, and when (for the notice)
    history: Vec<String>,
    history_pos: usize,
    scroll: usize,            // how many lines we are scrolled up from the bottom
    running: Option<Running>, // the program that is running now, if any
    asking: bool,             // the running program is askclaude, so its output is Claude's answer
    started: Instant,         // when the last command started, for the "Ran for" line
    problems: Problems,       // errors and warnings seen in the running program's output
    selected: usize,          // which row of the command list is picked
    show_all: bool,           // Tab on an empty input shows every command
    rust_version: String,
    picker: Option<Picker>, // the model/effort picker, while it is open
    question: Option<question::Card>, // Claude's or Codex's question card, while it is open
    approval: Option<approve::Approval>, // Claude wants to change a file: the Yes/No card
    approvals_waiting: Vec<approve::Approval>, // it asked more at once: these come after
    agents: agents::Agents, // the helper agents of the answer, and what they said
    past_agents: Vec<agents::Agent>, // the ones of older answers
    viewing: Option<String>, // the agent whose page is open
    undo: undo::Undo, // what the AIs changed in your files
    question_waiting: Option<question::Card>, // its question came while you were typing
    ai_running: Option<Running>, // Claude or Codex; `running` is your own command, next to it
    ai_started: Instant,
    ai_folder: std::path::PathBuf, // where it works, also after you go somewhere else with cd
    ai_talks: bool,       // what is said now is a part of the answer
    answer_end: usize,    // the line where the answer goes on
    typed_at: Option<Instant>,
    esc_at: Option<Instant>, // when Esc was pressed while something was busy: again stops it
    mode: Mode,
    language: Mode,      // the language you're in (stays the same in claude and codex mode)
    ran_in: Mode,        // the language of the running command, also after you go to another one
    python_session: Option<(std::path::PathBuf, Running)>, // the Python that runs your lines, while it waits, and which one it is
    session_python: std::path::PathBuf, // the same, for the one running now
    python_names: Vec<String>, // the names you made in it
    ai: ask::Ai,         // who ask goes to in rust mode
    asked: ask::Ai,      // who is answering now (or answered last)
    gpt: String,         // the ChatGPT model you picked
    turn: Option<codex::Turn>, // the question Codex is answering
    allow_changes: bool, // "Yes, and allow all changes" was picked for this answer
    input_wrap: (usize, usize), // the input's first shown row and letters per row (set while drawing)
    model: usize,           // which of ask::MODELS ask uses
    effort: usize,          // which of ask::EFFORTS ask uses
    tokens: TokenCount,     // tokens Claude wrote for the current question
    cost: Option<(u64, Option<f64>)>, // the last answer's tokens used and price in dollars (if known)
    spent: (u64, f64),            // tokens and dollars since Velora was opened (shown in the header)
    limits: Option<String>,       // how full your limits are, like "5h 12% · week 40%"
    answer_open: bool,      // the last answer line is unfinished: more text goes on its end
    waiting_messages: waiting::Waiting, // messages for an AI that is still busy
    run_next: Option<String>, // a command a click asked for, run by the main loop
    talk_read: u64, // how much of the team chat's file is on the screen (talk.rs)
    other: Option<Box<together::Answer>>, // Claude and Codex both work: the one that isn't in front
    mail: together::Mail, // what they say to each other
}

impl App {
    fn new() -> App {
        let rust_version = Command::new("rustc")
            .arg("--version")
            .output()
            .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
            .unwrap_or_else(|_| "rustc not found".to_string());
        let (model, effort) = load_settings(&settings_path());
        let (ai, gpt) = ask::load_ai();
        let mut app = App {
            lines: Vec::new(),
            input: String::new(),
            cursor: 0,
            input_selected: false,
            theme: setup::theme(),
            search: None,
            logo_at: None,
            logo_drawn: None,
            logo_dirty: true,
            logo_cache: (String::new(), String::new()),
            logo_pixels: 60,
            logo_columns: 7,
            cursor_spot: (0, 0),
            list_area: None,
            clickable: Vec::new(),
            drag: None,
            waiting: Vec::new(),
            copied: None,
            history: Vec::new(),
            history_pos: 0,
            scroll: 0,
            running: None,
            asking: false,
            started: Instant::now(),
            problems: Problems::default(),
            selected: 0,
            show_all: false,
            rust_version,
            picker: None,
            question: None,
            approval: None,
            approvals_waiting: Vec::new(),
            undo: undo::Undo::default(),
            question_waiting: None,
            ai_running: None,
            ai_started: Instant::now(),
            ai_folder: std::path::PathBuf::new(),
            ai_talks: false,
            answer_end: 0,
            typed_at: None,
            esc_at: None,
            mode: Mode::Rust,
            language: Mode::Rust,
            ran_in: Mode::Rust,
            python_session: None,
            session_python: Default::default(),
            python_names: Vec::new(),
            ai,
            asked: ai,
            gpt,
            turn: None,
            allow_changes: false,
            input_wrap: (0, 1),
            model,
            effort,
            tokens: TokenCount::default(),
            cost: None,
            spent: (0, 0.0),
            limits: None,
            answer_open: false,
            waiting_messages: Default::default(),
            agents: Default::default(),
            past_agents: Vec::new(),
            viewing: None,
            run_next: None,
            talk_read: 0,
            other: None,
            mail: Default::default(),
        };
        // The first time, a short guide; after that a one-line welcome.
        let welcomed = commands::data_dir().join("welcomed");
        if welcomed.exists() {
            app.say("Welcome to Velora Terminal! Type help to see the commands.", ACCENT);
        } else {
            app.guide();
            let _ = std::fs::create_dir_all(commands::data_dir());
            let _ = std::fs::write(welcomed, "");
        }
        app
    }

    /// Adds one line to the screen.
    fn say(&mut self, text: &str, color: Color) {
        let end = self.talk_end();
        self.lines.insert(end, (text.replace('\t', "    "), color));
        if self.ai_talks {
            self.answer_end = end + 1;
        }
        // The other AI's answer is further down: it moves too.
        self.other.iter_mut().filter(|other| other.answer_end > end).for_each(|other| other.answer_end += 1);
        if self.lines.len() > 5000 {
            self.lines.drain(..1000); // keep memory small in very long sessions
            self.answer_end = self.answer_end.saturating_sub(1000);
            self.other.iter_mut().for_each(|other| other.answer_end = other.answer_end.saturating_sub(1000));
        }
    }

    /// Where the next line goes: at the end. But what Claude or Codex says stays together, above
    /// the commands you ran while it was busy.
    pub(crate) fn talk_end(&self) -> usize {
        if self.ai_talks { self.answer_end.min(self.lines.len()) } else { self.lines.len() }
    }

    /// What `talk` says is a part of the AI's answer.
    pub(crate) fn as_ai(&mut self, talk: impl FnOnce(&mut Self)) {
        let before = std::mem::replace(&mut self.ai_talks, true);
        talk(self);
        self.ai_talks = before;
    }

    /// Are you typing right now? Then a card waits a second, so your next key doesn't answer it by accident.
    pub(crate) fn typing(&self) -> bool {
        self.typed_at.is_some_and(|at| at.elapsed() < Duration::from_secs(1))
    }

    /// Was Esc just pressed? Then once more stops what's busy.
    pub(crate) fn esc_once(&self) -> bool {
        self.esc_at.is_some_and(|at| at.elapsed() < Duration::from_millis(1500))
    }

    /// Esc a second time: stops the running command, or else the AI (both, if both work).
    fn stop_running(&mut self) {
        if let Some(running) = &mut self.running {
            running.stop();
            return self.say("(stopped)", Color::LightRed);
        }
        self.waiting_messages.pause();
        self.stop_mail();
        self.stop_ai("(interrupted)");
        if self.other.as_ref().is_some_and(|other| other.asking) {
            self.swap_ais();
            self.stop_ai("(interrupted)");
        }
    }

    /// Stops the AI in front.
    fn stop_ai(&mut self, why: &str) {
        if let Some(ai) = &mut self.ai_running {
            ai.stop();
        }
        self.turn = None;
        self.approval = None;
        self.approvals_waiting.clear();
        self.as_ai(|app| app.say(why, Color::LightRed));
    }

    /// Puts a new text in the input box, with the cursor at its end.
    fn set_input(&mut self, text: String) {
        self.cursor = text.chars().count();
        self.input = text;
        self.selected = 0;
        self.show_all = false;
    }

    /// The commands to suggest above the input (none while a program runs).
    fn suggestions(&self) -> Vec<&'static (&'static str, &'static str, &'static str)> {
        if self.mode.is_ai() || self.running.is_some() || self.picker.is_some() || self.question.is_some() || self.approval.is_some() {
            Vec::new()
        } else if self.show_all && self.input.is_empty() {
            commands::list(self.language)
        } else if self.language == Mode::Python && self.python_names.iter().any(|name| name == self.input.trim()) {
            Vec::new() // your own name: Enter shows its value
        } else {
            let list = completions(&self.input, self.language);
            // Nothing starts with the typed word? Offer a close spelling ("did you mean").
            match closest(self.input.trim(), self.language) {
                Some(close) if list.is_empty() && !self.input.contains([' ', '\n']) => vec![close],
                _ => list,
            }
        }
    }

    /// Reads what Claude or Codex sent, and notices when the answer is done.
    fn show_answer(&mut self) {
        let Some(ai) = &mut self.ai_running else { return };
        let mut new_lines = Vec::new();
        let exit_code = ai.poll(&mut new_lines);
        for (line, color) in new_lines {
            match self.asked {
                ask::Ai::Codex if color == Color::Reset => self.codex_stream(&line),
                ask::Ai::Codex => self.turn.iter_mut().for_each(|turn| turn.log = line.clone()), // its other lines are its own log
                // Claude's normal output (not its errors) is stream-json: ask.rs reads it.
                ask::Ai::Claude if color == Color::Reset => self.stream(&line),
                ask::Ai::Claude => self.say(&line, color),
            }
        }
        let Some(code) = exit_code else { return };
        self.ai_running = None;
        self.asking = false;
        self.agents.all_stop();
        self.waiting_messages.answer_done(code == 0);
        // What the answer used: tokens, money, and how full your limits are now.
        let name = if App::has_both() { format!("{} worked", self.asked.name()) } else { "Worked".into() };
        let mut time = format!("* {name} for {:.1}s", self.ai_started.elapsed().as_secs_f32());
        if let Some((tokens, usd)) = self.cost.take() {
            time += &format!(" · {tokens} tokens");
            if let Some(usd) = usd {
                time += &format!(" · {}", ui::money(usd));
            }
        }
        if let Some(limits) = self.limits.take() {
            time += &format!(" · {limits}");
        }
        if code == 0 {
            self.find_letter(); // it said something to the other AI
            self.find_question(); // Claude asked you something: show it as a card
            if self.typing() {
                self.question_waiting = self.question.take();
            }
        }
        self.say(&time, Color::DarkGray);
        // Both work: undo takes back what they did together.
        if self.other.as_ref().is_none_or(|other| !other.asking) {
            self.offer_undo();
        }
        if code != 0
            && let Some(turn) = self.turn.take()
            && !turn.done
        {
            self.say(&format!("x Codex stopped without an answer. {}", turn.log), ERROR);
        }
    }

    /// Shows new output from the running program, and notices when it ends.
    fn show_output(&mut self) {
        let Some(running) = &mut self.running else { return };
        let mut new_lines = Vec::new();
        let exit_code = running.poll(&mut new_lines);
        // A mistake in a Python line doesn't end Python, so there's no "Failed" line to ask about: its error gets that.
        if running.was_session() {
            for (line, color) in new_lines.iter_mut().filter(|(line, color)| *color == Color::LightRed && python::error_name(line).is_some()) {
                (*line, *color) = (format!("x {}", line.trim()), ERROR);
            }
        }
        for (line, color) in new_lines {
            let line = languages::tidy(self.ran_in, &line);
            let said = languages::said(self.ran_in, &line);
            let color = if said.is_some() { Color::LightRed } else { color };
            if self.problems.add(&line, said) {
                self.say(&line, color);
            }
        }
        if let Some(code) = exit_code {
            if let Some(mut running) = self.running.take() {
                if running.stays() {
                    self.python_names = std::mem::take(&mut running.names);
                    self.python_session = Some((self.session_python.clone(), running));
                } else if running.was_session() && !std::mem::take(&mut self.python_names).is_empty() {
                    self.say("Python was stopped, so the names you made are gone.", ACCENT);
                }
            }
            let problems = std::mem::take(&mut self.problems);
            self.say(&format!("* Ran for {:.1}s", self.started.elapsed().as_secs_f32()), Color::DarkGray);
            if code == 0 {
                return;
            }
            // PowerShell didn't know the word: one short, friendly hint instead of its long error.
            if let Some(word) = problems.unknown {
                self.say(&format!("x '{word}' isn't a command."), ERROR);
                if let Some(command) = closest(&word, self.language) {
                    self.say(&format!("Did you mean {}?", command.0), ERROR);
                }
                return;
            }
            problems.summary(code).iter().for_each(|line| self.say(line, ERROR));
            if let Some(why) = languages::crashed(self.ran_in, code) {
                self.say(&format!("  {why}"), ERROR);
            }
        }
    }

    fn run(&mut self, terminal: &mut DefaultTerminal) -> io::Result<()> {
        let mut edge_set = Instant::now();
        loop {
            self.show_output();
            self.as_ai(Self::show_talk);
            for _ in 0..2 {
                self.as_ai(Self::show_answer);
                self.swap_ais(); // Claude and Codex both work: twice, so they're back in place
            }
            self.pick_front();
            if !self.typing() {
                if self.approval.is_none() && !self.approvals_waiting.is_empty() {
                    let next = self.approvals_waiting.remove(0);
                    self.ask_permission(next);
                }
                if self.question_waiting.is_some() {
                    self.question = self.question_waiting.take();
                }
            }
            self.send_waiting();
            if let Some(release) = update::take_newer() {
                self.say(&format!("  ↑ Velora v{} is out. Type update, or click here, to get it.", release.version), crate::ui::BLUE);
            }
            if let Some(text) = codex::take_news() {
                self.say(&text, ACCENT);
            }
            if let Some((text, ok)) = remote::take_news() {
                self.say(&text, if ok { ACCENT } else { ERROR });
            }
            // Just got Claude Pro, Max or Ultra? A page to celebrate, with what it unlocks.
            let news = plan::take_news();
            if news.as_deref() == Some(plan::APP) {
                self.say("✓ Found the Claude app, without a paid Claude plan. So ask, why and claude mode open your question in the app,", ACCENT);
                self.say("  with Haiku or Sonnet. Type model to pick one.", ACCENT);
            } else if let Some(plan) = news {
                let _ = execute!(io::stdout(), ratatui::crossterm::event::DisableMouseCapture);
                ratatui::restore();
                plan::congratulate(&self.theme, &plan)?;
                self.come_back(terminal)?;
            }
            if let Some(line) = self.run_next.take()
                && !self.busy()
            {
                self.start_line(&line, false);
                if self.handle(self.read(&line), terminal)? {
                    return Ok(());
                }
            }
            // ratatui shows the cursor after writing the changed letters and only then moves it to
            // the input box, so it flashed as a "|" on the shimmering word. Hide it while drawing,
            // and ask the terminal to show the whole frame at once (a "synchronized update").
            use ratatui::crossterm::{execute, terminal::{BeginSynchronizedUpdate, EndSynchronizedUpdate}};
            execute!(io::stdout(), BeginSynchronizedUpdate)?;
            terminal.hide_cursor()?;
            terminal.draw(|frame| {
                self.draw(frame);
                self.mark_drag(frame.buffer_mut());
            })?;
            self.draw_logo()?;
            // Windows Terminal forgets the window edge's colour when it reloads its settings (a theme
            // change in any Velora window makes it do that), so set it again twice a second.
            if edge_set.elapsed() > Duration::from_millis(500) {
                ui::window_background(&self.theme);
                ui::selection_colour(Some(&self.theme));
                edge_set = Instant::now();
            }
            execute!(io::stdout(), EndSynchronizedUpdate)?;
            // Wait a short time for a key. If none comes, loop anyway so new output gets drawn.
            let event = if !self.waiting.is_empty() {
                self.waiting.remove(0)
            } else if event::poll(Duration::from_millis(50))? {
                event::read()?
            } else {
                continue;
            };
            let key = match event {
                Event::Key(key) => key,
                Event::Mouse(mouse) => {
                    self.mouse(mouse);
                    continue;
                }
                Event::Resize(..) => {
                    self.logo_dirty = true; // a resize wipes the picture
                    self.fit_logo(); // and zooming changes the letter size
                    continue;
                }
                _ => continue,
            };
            if key.kind != KeyEventKind::Press {
                continue; // Windows also sends key releases; ignore them
            }
            let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
            // Dragged text stays marked until the next key. If that is Ctrl+C, it's copied.
            if let Some(drag) = self.drag.take()
                && ctrl
                && key.code == KeyCode::Char('c')
                && !drag.text.is_empty()
            {
                self.copy(&drag.text);
                continue;
            }
            // Ctrl+C only copies what you selected. It never stops or closes anything: that's Esc, twice.
            if ctrl && key.code == KeyCode::Char('c') && !self.input_selected {
                continue;
            }
            // Claude's Yes/No card for a change takes every key while it is open.
            if self.approval.is_some() {
                self.approval_key(key.code);
                continue;
            }
            // Claude's question card takes every key while it is open.
            if self.question.is_some() {
                self.question_key(match key.code {
                    KeyCode::Char(_) if ctrl && !key.modifiers.contains(KeyModifiers::ALT) => KeyCode::Null, // not a letter of your answer
                    code => code,
                });
                continue;
            }
            // The model/effort picker takes every key while it is open.
            if self.picker.is_some() {
                self.picker_key(key.code);
                continue;
            }
            if key.code == KeyCode::Esc && self.viewing.is_some() && self.search.is_none() {
                self.view(None);
                continue;
            }
            self.typed_at = Some(Instant::now());
            // Ctrl+R searches the commands you typed before, newest first, like in PowerShell.
            if ctrl && key.code == KeyCode::Char('r') {
                match &mut self.search {
                    Some((_, skip)) => *skip += 1, // again: an older match
                    None => self.search = Some((String::new(), 0)),
                }
                continue;
            }
            if let Some((query, skip)) = &mut self.search {
                match key.code {
                    KeyCode::Char(c) if !ctrl => {
                        query.push(c);
                        *skip = 0;
                    }
                    KeyCode::Backspace => {
                        query.pop();
                        *skip = 0;
                    }
                    // Enter or Tab: take the match into the input; Esc: stop searching.
                    KeyCode::Enter | KeyCode::Tab => {
                        if let Some(found) = find_in_history(&self.history, query, *skip).cloned() {
                            self.set_input(found);
                        }
                        self.search = None;
                    }
                    _ => self.search = None,
                }
                continue;
            }
            // Ctrl+A selects everything typed; the next key acts on all of it.
            if ctrl && key.code == KeyCode::Char('a') {
                self.input_selected = !self.input.is_empty();
                continue;
            }
            if std::mem::take(&mut self.input_selected) {
                if ctrl && key.code == KeyCode::Char('c') {
                    // Ctrl+C copies the selection (it doesn't quit), and a notice says so.
                    self.copy(&self.input.clone());
                    continue;
                }
                if !ctrl && edit_selected(&mut self.input, &mut self.cursor, key.code) {
                    continue;
                }
            }
            // Pasted text goes into the input line in one go; Enter is up to you.
            if let (false, KeyCode::Char(c)) = (ctrl, key.code) {
                let text = self.typed_or_pasted(c)?;
                let text = if self.input.is_empty() { text.trim_start_matches('/') } else { &text }; // commands need no "/"
                self.input.insert_str(byte_index(&self.input, self.cursor), text);
                self.cursor += text.chars().count();
                self.selected = 0;
                self.show_all = false;
                continue;
            }
            // Typing and cursor keys change the input line; everything else is handled below.
            if !ctrl && edit(&mut self.input, &mut self.cursor, key.code) {
                self.selected = 0;
                self.show_all = false;
                continue;
            }
            // While the command list is open, Up/Down/Tab/Enter work on it.
            let list = self.suggestions();
            let picked = list.get(self.selected).or(list.last()).copied();
            // Enter only fills in real completions; a "did you mean" guess needs Tab,
            // so a shell word like `dir` still runs when Enter is pressed.
            let typed = self.input.trim_start_matches('/').to_string();
            // (dir on its own shows your files, so Enter doesn't make it Python's dir( .)
            let fills = |name: &str| name != typed && !(typed == "dir" && key.code == KeyCode::Enter) && (key.code == KeyCode::Tab || name.starts_with(typed.as_str()));
            match key.code {
                // Esc clears the input. Twice stops what's busy.
                KeyCode::Esc if self.running.is_some() || self.asking => {
                    if self.esc_once() {
                        self.esc_at = None;
                        self.stop_running();
                    } else {
                        self.esc_at = Some(Instant::now());
                        self.set_input(String::new());
                    }
                }
                KeyCode::Esc => self.set_input(String::new()),
                // Shift+Tab: rust mode, claude mode, codex mode (the ones you have).
                KeyCode::BackTab => self.switch_mode(),
                KeyCode::PageUp => self.scroll += 10,
                KeyCode::PageDown => self.scroll = self.scroll.saturating_sub(10),
                KeyCode::Up if !list.is_empty() => self.selected = self.selected.min(list.len() - 1).saturating_sub(1),
                KeyCode::Down if !list.is_empty() => self.selected = (self.selected + 1).min(list.len() - 1),
                KeyCode::Tab if self.input.is_empty() && self.running.is_none() && !self.mode.is_ai() => self.show_all = true,
                // Fill in the picked command, unless it is already typed in full (then Enter runs it).
                // ("no" is an answer to an AI that works, not the start of notes.)
                KeyCode::Tab | KeyCode::Enter if picked.is_some_and(|(name, _, _)| fills(name)) && !(key.code == KeyCode::Enter && ["no", "do"].contains(&typed.as_str()) && !self.listeners(&typed).is_empty()) => {
                    let (name, args, _) = picked.unwrap();
                    self.set_input(if args.is_empty() { name.to_string() } else { format!("{name} ") });
                }
                KeyCode::Up if self.history_pos > 0 => {
                    self.history_pos -= 1;
                    self.set_input(self.history[self.history_pos].clone());
                }
                KeyCode::Down if self.history_pos < self.history.len() => {
                    self.history_pos += 1;
                    self.set_input(self.history.get(self.history_pos).cloned().unwrap_or_default());
                }
                // Claude or Codex still works, and this isn't a command: it's for them, and waits in line.
                KeyCode::Enter if !self.listeners(&self.input).is_empty() => {
                    let text = std::mem::take(&mut self.input);
                    self.cursor = 0;
                    self.view(None);
                    self.history.push(text.clone());
                    self.history_pos = self.history.len();
                    self.mail_may_go();
                    for who in self.listeners(&text) {
                        self.wait_in_line(who, text.trim());
                    }
                }
                KeyCode::Enter => {
                    let line = std::mem::take(&mut self.input);
                    self.cursor = 0;
                    self.view(None);
                    // While a program runs, what you type is its input (e.g. a guess in the guessing game).
                    if let Some(running) = &mut self.running {
                        if line.starts_with('/') {
                            self.say("A program is still running. Wait for it, or press Esc twice to stop it.", Color::LightRed);
                        } else {
                            running.send_line(&line);
                            self.say(&line, Color::Gray);
                        }
                        continue;
                    }
                    if line.trim().is_empty() {
                        if self.mode.is_ai() {
                            self.send_now(0); // they waited for you
                        }
                        continue;
                    }
                    // In claude and codex mode every line is a question (but undo, redo and agents); in rust and python mode it's a command.
                    let question = self.mode.is_ai() && !["undo", "redo", "agents"].contains(&line.trim());
                    self.start_line(&line, question);
                    let action = if question { commands::Action::Ask(None, line.trim().to_string()) } else { self.read(&line) };
                    if self.handle(action, terminal)? {
                        return Ok(());
                    }
                }
                _ => {}
            }
        }
    }
}

/// Byte position of character number `index` in `text` (Rust strings are indexed by bytes,
/// and characters like 🦀 take more than one byte).
fn byte_index(text: &str, index: usize) -> usize {
    text.char_indices().nth(index).map_or(text.len(), |(byte, _)| byte)
}

/// Changes the input line for one editing key. Returns true when the key was an editing key.
fn edit(input: &mut String, cursor: &mut usize, key: KeyCode) -> bool {
    let len = input.chars().count();
    match key {
        KeyCode::Char('/') if input.is_empty() => {} // commands need no "/", so a leading one isn't typed
        KeyCode::Char(c) => {
            input.insert(byte_index(input, *cursor), c);
            *cursor += 1;
        }
        KeyCode::Backspace if *cursor > 0 => {
            *cursor -= 1;
            input.remove(byte_index(input, *cursor));
        }
        KeyCode::Delete if *cursor < len => {
            input.remove(byte_index(input, *cursor));
        }
        KeyCode::Backspace | KeyCode::Delete => {} // nothing to delete
        KeyCode::Left => *cursor = cursor.saturating_sub(1),
        KeyCode::Right => *cursor = (*cursor + 1).min(len),
        KeyCode::Home => *cursor = 0,
        KeyCode::End => *cursor = len,
        _ => return false,
    }
    true
}

/// A key pressed while all of the input is selected (Ctrl+A). Typing or deleting replaces it all,
/// arrow keys just go to the start or end. Returns true when nothing more needs to happen.
impl App {
    /// The mouse: the wheel scrolls the output; a click on the effort or the model at the
    /// bottom right opens its list.
    /// To the next mode, with Shift+Tab or a click on the mode's name.
    fn switch_mode(&mut self) {
        self.set_mode(self.mode.next());
    }

    fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
        self.show_all = false;
        if !mode.is_ai() {
            self.language = mode;
        }
        if mode == Mode::Python && python::program().is_none() {
            self.say(python::MISSING, ERROR);
        }
        if let Some(why) = languages::of(mode).and_then(|language| language.missing()) {
            self.say(why, ERROR);
        }
    }

    /// The version at the top: the one of the language's mode you're in, else Rust's.
    fn language_version(&self) -> &str {
        if let Some(language) = languages::of(self.mode) {
            return language.version().unwrap_or("not on this computer yet");
        }
        if self.mode == Mode::Python { python::version().unwrap_or("Python not found") } else { &self.rust_version }
    }

    /// Shows and remembers a line you typed or clicked, right before it runs. (Gray, so a click on an old question never runs it.)
    fn start_line(&mut self, line: &str, question: bool) {
        self.view(None);
        self.mail_may_go();
        self.history.push(line.to_string());
        self.history_pos = self.history.len();
        self.say(&format!("> {line}"), if question { Color::Gray } else { Color::White });
        self.started = Instant::now();
        self.undo.you_ran_something();
    }

    /// Reads a typed command in the language you're in.
    fn read(&self, line: &str) -> commands::Action {
        let folder = std::env::current_dir().unwrap_or_default();
        if let Some(language) = languages::of(self.language) {
            return languages::parse(language, line, &folder);
        }
        let word = line.trim().split(' ').next().unwrap_or("").trim_start_matches('/');
        // Another language's project: nothing of this one runs in it, or is made in it.
        if let Some(why) = languages::in_the_way(self.language, word, &folder) {
            return commands::Action::Say(why);
        }
        if self.language == Mode::Python {
            return python::parse(line, &folder, &self.python_names);
        }
        match python::not_rust(word, &folder) {
            Some(why) => commands::Action::Say(why.into()),
            None => parse(line),
        }
    }

    /// Draws the logo picture in the header's empty corner, when it is new or was wiped.
    fn draw_logo(&mut self) -> io::Result<()> {
        if self.logo_at.is_some() && (self.logo_dirty || self.logo_at != self.logo_drawn) {
            use ratatui::crossterm::cursor::MoveTo;
            use std::io::Write;
            if self.logo_cache.0 != self.theme || self.logo_cache.1.is_empty() {
                self.logo_cache = (self.theme.clone(), logo::picture(&logo::pixels(&self.theme, self.logo_pixels), self.logo_pixels, self.logo_columns - 1));
            }
            let (x, y) = self.logo_at.unwrap_or_default();
            let mut out = io::stdout();
            ratatui::crossterm::execute!(out, MoveTo(x, y))?;
            out.write_all(self.logo_cache.1.as_bytes())?;
            ratatui::crossterm::execute!(out, MoveTo(self.cursor_spot.0, self.cursor_spot.1))?;
        }
        self.logo_drawn = self.logo_at;
        self.logo_dirty = false;
        Ok(())
    }

    /// Sizes the logo from the real letter size: as tall as the 3 header lines.
    fn fit_logo(&mut self) {
        let answer = cell_pixels();
        let (width, height) = answer.unwrap_or((10, 20)); // a usual size if the terminal won't say
        let size = 3 * height as usize;
        let columns = size.div_ceil(width as usize) as u16 + 1;
        if (size, columns) != (self.logo_pixels, self.logo_columns) {
            self.logo_pixels = size;
            self.logo_columns = columns;
            self.logo_cache.1.clear(); // make the picture again at the new size
        }
        let how = if answer.is_some() { "from the terminal" } else { "guessed" };
        commands::log(&format!("letter size {width}x{height} px ({how}), logo {size} px over {columns} columns"));
    }

    /// Is the mouse over the command list? Then the wheel moves through the list.
    fn over_list(&self, column: u16, row: u16) -> bool {
        self.list_area.is_some_and(|area| area.contains(ratatui::layout::Position { x: column, y: row }))
    }

    fn mouse(&mut self, mouse: ratatui::crossterm::event::MouseEvent) {
        use ratatui::crossterm::event::{MouseButton, MouseEventKind};
        let last = self.suggestions().len().saturating_sub(1);
        match mouse.kind {
            MouseEventKind::ScrollUp if self.over_list(mouse.column, mouse.row) => self.selected = self.selected.saturating_sub(1),
            MouseEventKind::ScrollDown if self.over_list(mouse.column, mouse.row) => self.selected = (self.selected + 1).min(last),
            // Click or drag on the list's scrollbar (its right edge) to jump through the list.
            MouseEventKind::Down(MouseButton::Left) | MouseEventKind::Drag(MouseButton::Left)
                if self.over_list(mouse.column, mouse.row) && self.list_area.is_some_and(|a| mouse.column + 1 == a.right() && last + 1 > a.height as usize) =>
            {
                let area = self.list_area.unwrap_or_default();
                let fraction = (mouse.row - area.y) as usize * last / (area.height as usize - 1).max(1);
                self.selected = fraction.min(last);
            }
            MouseEventKind::ScrollUp => {
                self.scroll += 3;
                self.drag = None; // the text moved away from under the mark
            }
            MouseEventKind::ScrollDown => {
                self.scroll = self.scroll.saturating_sub(3);
                self.drag = None;
            }
            // Press, move and let go marks the text in between, for Ctrl+C. Letting go on the same spot is a click.
            MouseEventKind::Down(MouseButton::Left) => {
                let spot = (mouse.column, mouse.row);
                self.drag = Some(select::Drag { from: spot, to: spot, text: String::new() });
            }
            MouseEventKind::Drag(MouseButton::Left) => {
                if let Some(drag) = &mut self.drag {
                    drag.to = (mouse.column, mouse.row);
                }
            }
            MouseEventKind::Up(MouseButton::Left) if self.drag.as_ref().is_some_and(|drag| drag.from != drag.to) => {}
            MouseEventKind::Up(MouseButton::Left) if self.drag.take().is_some() => {
                let spot = ratatui::layout::Position { x: mouse.column, y: mouse.row };
                let Some((area, click)) = self.clickable.iter().find(|(area, _)| area.contains(spot)).cloned() else { return };
                use crate::ui::Click;
                match click {
                    Click::ListRow(i) => {
                        if let Some((name, args, _)) = self.suggestions().get(i).copied() {
                            let fill = if args.is_empty() { name.to_string() } else { format!("{name} ") };
                            // Python's own words, like for, are only typed.
                            if let Some(Click::Run(command)) = commands::click_on(name, &commands::clickable(self.language), false) {
                                self.set_input(String::new());
                                self.run_next = Some(command);
                            } else {
                                self.set_input(fill);
                            }
                        }
                    }
                    Click::ApprovalRow(i) => {
                        if let Some(approval) = self.approval.take() {
                            self.answer_approval(approval, i);
                        }
                    }
                    Click::QuestionRow(i) => {
                        if let Some(card) = &mut self.question {
                            card.pages[card.page].selected = i;
                        }
                        self.answer_question();
                    }
                    Click::QuestionPage(i) => {
                        if let Some(card) = &mut self.question {
                            card.page = i;
                        }
                    }
                    Click::PickerRow(i) => {
                        if let Some(picker) = &mut self.picker {
                            picker.selected = i;
                        }
                        self.picker_key(KeyCode::Enter);
                    }
                    Click::Setting(pick) if self.picker.is_none() => self.open_setting(pick),
                    Click::Setting(_) => {}
                    Click::Input => {
                        // "› " takes 2 columns, then each letter one; long input wraps onto more rows.
                        let (first_row, width) = self.input_wrap;
                        let column = (mouse.column.saturating_sub(area.x + 2) as usize).min(width - 1);
                        let rows = ui::input_rows(&self.input, width);
                        let (start, text) = &rows[(first_row + mouse.row.saturating_sub(area.y) as usize).min(rows.len() - 1)];
                        self.cursor = start + column.min(text.chars().count());
                        self.input_selected = false;
                    }
                    Click::Mode if self.picker.is_none() && self.question.is_none() && self.approval.is_none() => self.switch_mode(),
                    Click::Mode => {} // a card is open: answer it first
                    // A card is open: answer it first.
                    Click::Run(_) | Click::Command(_) if self.picker.is_some() || self.question.is_some() || self.approval.is_some() => {}
                    Click::Run(command) => self.run_next = Some(command),
                    Click::Command(command) => self.set_input(command),
                    Click::SendNow(i) if self.picker.is_none() && self.question.is_none() => self.send_now(i),
                    Click::SendNow(_) => {} // a card is open: answer it first
                    Click::Unsend(i) => self.waiting_messages.remove(i),
                    Click::Update => self.run_next = Some("update".into()),
                    Click::Agent(name) => self.view(name),
                    Click::Undo => {
                        self.view(None);
                        self.say("> undo", Color::White);
                        self.undo(true);
                    }
                    Click::ApprovalPage(i) => {
                        if let Some(approval) = &mut self.approval {
                            approval.page = i;
                        }
                    }
                    Click::AskAbout(error) => {
                        self.view(None);
                        self.say("> ask about this error", Color::White);
                        self.ask_either(&format!("{}\n\n{error}", ABOUT_ERROR.replace("Rust", self.language())));
                    }
                    // VS Code's `code --goto file:line:column` opens the file at that spot.
                    Click::File(place) => self.open_place(&place),
                    Click::Link(link) => {
                        match crate::os::open_link(&link) {
                            Ok(_) => self.say(&format!("Opening {link} in your browser…"), ACCENT),
                            Err(e) => self.say(&format!("x Could not open the link: {e}"), ERROR),
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

impl App {
    /// Opens a clicked file in VS Code at its line; a folder in File Explorer (or Finder…), and files too without VS Code.
    fn open_place(&mut self, place: &str) {
        // A short path is from the current folder, or from the folder Claude works in.
        let find = |name: &str| {
            let path = match name.strip_prefix('~') {
                Some(rest) => commands::home().join(rest.trim_start_matches(['\\', '/'])),
                None => std::path::PathBuf::from(name),
            };
            let folders = [std::env::current_dir().ok(), commands::claude_dir().ok()];
            folders.into_iter().flatten().map(|folder| folder.join(&path)).find(|full| full.exists())
        };
        // As it is (hello2), without the line number (main.rs:4), or up to a space (C:\x\hello is not here).
        let shorter = std::iter::successors(Some(place), |place| place.rsplit_once(' ').map(|(start, _)| start));
        let found = shorter.flat_map(|place| [place, place.trim_end_matches(|c: char| c.is_ascii_digit() || c == ':')]).find_map(|name| Some((find(name)?, name)));
        let Some((full, name)) = found.filter(|(_, name)| !name.is_empty()) else {
            return self.say(&format!("x Couldn't find {place}"), ERROR);
        };
        let line = place[name.len()..].split(' ').next().unwrap_or(""); // ":4:20", or nothing
        let shown = full.display().to_string();
        let shown = if os::WINDOWS { shown.replace('/', "\\") } else { shown };
        let vs_code = os::find("code").filter(|_| !full.is_dir() && !full.extension().is_some_and(|e| ["zip", "exe", "png", "jpg", "ico"].contains(&e.to_string_lossy().to_lowercase().as_str())));
        let opened = match &vs_code {
            // Not through cmd /C: there a file named "a&calc.txt" would start calc.
            Some(code) => std::process::Command::new(code).arg("--goto").arg(format!("{shown}{line}")).spawn().map(|_| ()),
            None => os::show(std::path::Path::new(&shown)),
        };
        match opened {
            Ok(_) if vs_code.is_none() => self.say(&format!("Showing {shown} in {}…", os::FILES), ACCENT),
            Ok(_) => self.say(&format!("Opening {shown} in VS Code…"), ACCENT),
            Err(e) => self.say(&format!("x Could not open it: {e}"), ERROR),
        }
    }
}

/// Asks the terminal how big one letter is, in pixels. Windows Terminal answers "ESC[6;height;widtht",
/// which arrives like typed keys. None if no answer comes quickly.
fn cell_pixels() -> Option<(u16, u16)> {
    use std::io::Write;
    if !os::WINDOWS {
        // Linux and macOS know the window's size in pixels, if the terminal told them.
        let window = ratatui::crossterm::terminal::window_size().ok()?;
        let size = (window.width.checked_div(window.columns)?, window.height.checked_div(window.rows)?);
        return Some(size).filter(|(width, height)| *width > 0 && *height > 0);
    }
    let mut out = io::stdout();
    out.write_all(b"\x1b[16t").ok()?;
    out.flush().ok()?;
    let mut reply = String::new();
    let deadline = Instant::now() + Duration::from_millis(300);
    while Instant::now() < deadline && !reply.ends_with('t') {
        if event::poll(Duration::from_millis(20)).ok()? {
            if let Ok(Event::Key(key)) = event::read() {
                if let (KeyEventKind::Press, KeyCode::Char(c)) = (key.kind, key.code) {
                    reply.push(c);
                }
            }
        }
    }
    let numbers: Vec<u16> = reply.trim_start_matches('[').trim_end_matches('t').split(';').filter_map(|n| n.parse().ok()).collect();
    match numbers[..] {
        [6, height, width] if height > 0 && width > 0 => Some((width, height)),
        _ => None,
    }
}

/// What Claude is asked when you click "Ask AI about this" under an error.
const ABOUT_ERROR: &str = "I got this error in my terminal. In simple words for a Rust beginner: what does it mean and what should I do? If it's about my code, say which file and line, and give a hint or a tiny example, but don't write the whole fixed code for me. Here is the error:";

/// The `skip`-th newest command you typed that contains `query`.
pub(crate) fn find_in_history<'a>(history: &'a [String], query: &str, skip: usize) -> Option<&'a String> {
    history.iter().rev().filter(|line| line.contains(query)).nth(skip)
}

/// Base64: every 3 bytes become 4 letters from this alphabet; "=" fills the end.
fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::new();
    for chunk in bytes.chunks(3) {
        let n = (chunk[0] as u32) << 16 | (*chunk.get(1).unwrap_or(&0) as u32) << 8 | *chunk.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            text.push(if i <= chunk.len() { LETTERS[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    text
}

fn edit_selected(input: &mut String, cursor: &mut usize, key: KeyCode) -> bool {
    match key {
        KeyCode::Char(_) | KeyCode::Backspace | KeyCode::Delete => {
            input.clear();
            *cursor = 0;
            !matches!(key, KeyCode::Char(_)) // a typed letter still has to go in, by edit()
        }
        KeyCode::Left | KeyCode::Home => {
            *cursor = 0;
            true
        }
        KeyCode::Right | KeyCode::End => {
            *cursor = input.chars().count();
            true
        }
        _ => false,
    }
}

/// The commands that the typed text could become, matching all of it ("cargo b" → cargo build, cargo bench).
/// A typed "/" in front is ignored.
fn completions(input: &str, language: Mode) -> Vec<&'static (&'static str, &'static str, &'static str)> {
    let typed = input.trim_start().trim_start_matches('/');
    if typed.is_empty() {
        return Vec::new();
    }
    let mut list: Vec<_> = commands::list(language).into_iter().filter(|(name, _, _)| name.starts_with(typed)).collect();
    if language == Mode::Python {
        list.sort_by_key(|(name, _, _)| *name != typed); // the command help before Python's help(
    }
    list
}

/// Stops Windows itself from closing Velora on Ctrl+C, which it does when a program running in
/// Velora changed the console's settings. Programs started from here don't inherit this.
/// (On Linux and macOS, Ctrl+C is a key like any other while Velora is open.)
#[cfg(windows)]
fn ignore_ctrl_c() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetConsoleCtrlHandler(handler: extern "system" fn(u32) -> i32, add: i32) -> i32;
    }
    // 0 is Ctrl+C. Answering 1 means "handled"; the rest (like closing the window) works as usual.
    extern "system" fn handler(event: u32) -> i32 {
        (event == 0) as i32
    }
    // SAFETY: the handler is a plain function that lives as long as the program.
    unsafe { SetConsoleCtrlHandler(handler, 1) };
}

fn main() -> io::Result<()> {
    // NO_COLOR=1 (set where Velora may be launched from) turns colours off in crossterm and in
    // programs we start, like cargo and claude. Removing it here also cleans what they inherit.
    // SAFETY: no other threads exist yet, so nothing else can read the environment at the same time.
    unsafe { std::env::remove_var("NO_COLOR") };
    os::add_usual_folders();
    if std::env::args().any(|arg| arg == "--rust-hook") {
        return commands::rust_hook();
    }
    // velora --scan FILE KIND: the community check on GitHub runs this.
    if let [_, scan, file, kind] = &std::env::args().collect::<Vec<_>>()[..]
        && scan == "--scan"
    {
        scan::scan_for_github(file, kind);
        return Ok(());
    }
    // velora --talk NAME FILE: the chat between Claude, Codex and their agents. They start it themselves.
    if let [_, talk, ai, file] = &std::env::args().collect::<Vec<_>>()[..]
        && talk == "--talk"
    {
        talk::serve(ai, file);
        return Ok(());
    }
    if std::env::args().any(|arg| arg == "--statusline") {
        return commands::status_line();
    }
    // The setup and uninstall pages (Windows Settings' Uninstall button opens --uninstall).
    if std::env::args().any(|arg| arg == "--update-demo") {
        return update::demo();
    }
    if std::env::args().any(|arg| arg == "--uninstall") {
        return setup::uninstall();
    }
    // --setup, or this is a copy that isn't installed yet (like Velora-Setup.exe from a friend).
    let wants_setup = std::env::args().any(|arg| arg == "--setup")
        || (std::env::args().len() == 1 && !setup::is_installed_copy() && !setup::was_rusty());
    if wants_setup && !setup::setup()? {
        return Ok(());
    }
    setup::move_from_rusty();
    talk::clean_up();
    let mut app = App::new();
    let mut terminal = ratatui::init();
    ratatui::crossterm::execute!(io::stdout(), ratatui::crossterm::event::EnableMouseCapture)?; // clicks and the wheel
    ui::window_background(&app.theme);
    ratatui::crossterm::execute!(io::stdout(), ratatui::crossterm::terminal::SetTitle("Velora Terminal"))?; // the tab's name
    // The first time (or after a new install), make the icon and shortcuts in the theme's colours.
    if !logo::icon_path(&app.theme).exists() {
        setup::install(&app.theme, false); // icon, shortcuts, profile and the Installed apps entry
    }
    app.fit_logo();
    update::check_in_background(); // is there a newer Velora? (says so when the answer comes)
    codex::check_in_background(); // Codex, signed in? (shows the ChatGPT features)
    remote::check_in_background(); // Remote Control, still on from last time?
    plan::check_in_background(); // Claude Code and a Pro, Max or Ultra plan? (shows the Claude features)
    taskbar::apply(&logo::icon_path(&app.theme)); // own taskbar button
    #[cfg(windows)]
    ignore_ctrl_c();
    let result = app.run(&mut terminal);
    taskbar::restore();
    ratatui::crossterm::execute!(io::stdout(), ratatui::crossterm::event::DisableMouseCapture)?;
    ui::window_background("default"); // give the window its own colours back
    ui::selection_colour(None);
    ratatui::restore();
    // Don't leave a program running in the background after the app closes.
    let other = app.other.iter_mut().filter_map(|other| other.ai_running.as_mut());
    app.running.iter_mut().chain(&mut app.ai_running).chain(other).for_each(|running| running.stop());
    talk::clean_up();
    // After an update, start the new version in this same window.
    if let Some(new_velora) = update::restart_wanted() {
        let status = Command::new(new_velora).status()?;
        std::process::exit(status.code().unwrap_or(0));
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_stays_together_next_to_your_commands() {
        let mut app = App::new();
        app.lines.clear();
        app.say("> ask hi", Color::White);
        app.start_answer(ask::Ai::Claude, "C:\\x".into());
        app.as_ai(|app| app.add_answer("Use a "));
        app.say("> cargo run", Color::White);
        app.say("Hello!", Color::Reset);
        app.as_ai(|app| app.add_answer("Vec.\nIt grows.\n❓ Shall we?\n1. Yes\n2. No"));
        app.say("Bye!", Color::Reset);
        app.as_ai(App::find_question);
        app.as_ai(|app| app.say("* Worked", Color::DarkGray));
        let said: Vec<&str> = app.lines.iter().map(|(line, _)| line.as_str()).collect();
        assert_eq!(said, ["> ask hi", "Use a Vec.", "It grows.", "* Worked", "> cargo run", "Hello!", "Bye!"]);
        assert!(app.question.is_some());
        // A card for a change waits while you type: your next key was not meant for it.
        app.typed_at = Some(Instant::now());
        app.ask_permission(approve::Approval::default());
        assert!(app.approval.is_none() && app.approvals_waiting.len() == 1);
    }

    #[test]
    fn searches_history_newest_first() {
        let history = ["cargo run".to_string(), "ask why".to_string(), "cargo build".to_string()];
        assert_eq!(find_in_history(&history, "cargo", 0).unwrap(), "cargo build");
        assert_eq!(find_in_history(&history, "cargo", 1).unwrap(), "cargo run");
        assert_eq!(find_in_history(&history, "cargo", 2), None);
    }

    #[test]
    fn base64_matches_the_standard() {
        assert_eq!(base64(b"hi"), "aGk=");
        assert_eq!(base64(b"abc"), "YWJj");
        assert_eq!(base64("é".as_bytes()), "w6k=");
    }

    #[test]
    fn edits_at_the_cursor() {
        let mut input = String::from("crab");
        let mut cursor = 4;
        edit(&mut input, &mut cursor, KeyCode::Home);
        edit(&mut input, &mut cursor, KeyCode::Char('🦀'));
        assert_eq!((input.as_str(), cursor), ("🦀crab", 1));
        edit(&mut input, &mut cursor, KeyCode::Delete); // deletes the "c" after the cursor
        edit(&mut input, &mut cursor, KeyCode::Backspace); // deletes the 🦀 before it
        assert_eq!((input.as_str(), cursor), ("rab", 0));
        edit(&mut input, &mut cursor, KeyCode::Backspace); // nothing before the cursor
        edit(&mut input, &mut cursor, KeyCode::End);
        edit(&mut input, &mut cursor, KeyCode::Right); // can't go past the end
        edit(&mut input, &mut cursor, KeyCode::Left);
        edit(&mut input, &mut cursor, KeyCode::Char('i'));
        assert_eq!((input.as_str(), cursor), ("raib", 3));
        assert!(!edit(&mut input, &mut cursor, KeyCode::Enter));
    }

    #[test]
    fn keys_on_a_selected_input() {
        let (mut input, mut cursor) = (String::from("cargo"), 2);
        assert!(edit_selected(&mut input, &mut cursor, KeyCode::End));
        assert_eq!((input.as_str(), cursor), ("cargo", 5));
        assert!(edit_selected(&mut input, &mut cursor, KeyCode::Left));
        assert_eq!(cursor, 0);
        // A letter clears it all, then edit() types the letter.
        assert!(!edit_selected(&mut input, &mut cursor, KeyCode::Char('r')));
        edit(&mut input, &mut cursor, KeyCode::Char('r'));
        assert_eq!((input.as_str(), cursor), ("r", 1));
        assert!(edit_selected(&mut input, &mut cursor, KeyCode::Backspace));
        assert_eq!((input.as_str(), cursor), ("", 0));
        assert!(!edit_selected(&mut input, &mut cursor, KeyCode::Enter));
    }

    #[test]
    fn completes_the_typed_text() {
        assert_eq!(completions("help", Mode::Python)[0].0, "help");
        assert_eq!(completions("prin", Mode::Python)[0].0, "print(");
        assert!(completions("prin", Mode::Rust).is_empty()); // rust mode has none of Python's words
        let names = |input| completions(input, Mode::Rust).iter().map(|(name, _, _)| *name).collect::<Vec<_>>();
        assert_eq!(names("cla"), ["claude", "claudemode"]);
        assert_eq!(names("/cla"), ["claude", "claudemode"]); // a "/" is ignored
        assert_eq!(names("re"), ["remote", "release", "remove", "redo"]);
        assert_eq!(names("no"), ["notes", "note"]);
        // More than one word: the whole text is matched.
        assert_eq!(names("cargo b"), ["cargo build", "cargo build --release", "cargo bench"]);
        assert_eq!(names("rustup t").len(), 6); // toolchain list/install/uninstall, target list/add/remove
        assert!(names("cargo").len() > 40);
        assert!(names("run x").is_empty());
        assert!(names("").is_empty());
        assert!(names("/").is_empty());
    }
}
