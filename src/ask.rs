// askclaude: asks Claude a question from inside Velora Terminal.
// First a small picker chooses the model and effort, then `claude -p` runs in the background
// and its answer streams in, word by word, like in Claude Code.

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use ratatui::crossterm::event::KeyCode;
use ratatui::style::Color;

use crate::{App, Mode};
use crate::commands::{NOTES, claude_dir, data_dir};
use crate::ui::{ACCENT, ANSWER};

/// The Claude models ask can use: (name shown, id for --model).
/// First the newest ones, from the fastest to the strongest. Then the "Other models" row,
/// which isn't a model: it opens the list of everything below it. The last row there goes back.
pub(crate) const MODELS: [(&str, &str); 16] = [
    ("Haiku 5.5", "claude-haiku-5-5"),
    ("Sonnet 5.6", "claude-sonnet-5-6"),
    ("Opus 5.6", "claude-opus-5-6"),
    ("Fable 5.2", "claude-fable-5-2"),
    ("Other models", "all the older ones"),
    ("Haiku 4.5", "claude-haiku-4-5"),
    ("Sonnet 5", "claude-sonnet-5"),
    ("Sonnet 4.6", "claude-sonnet-4-6"),
    ("Opus 5", "claude-opus-5"),
    ("Opus 4.8", "claude-opus-4-8"),
    ("Opus 4.7", "claude-opus-4-7"),
    ("Opus 4.6", "claude-opus-4-6"),
    ("Opus 4.5", "claude-opus-4-5"),
    ("Fable 5.1", "claude-fable-5-1"),
    ("Fable 5", "claude-fable-5"),
    ("Newest models", "back to the newest ones"),
];

/// Where the "Other models" row is in MODELS.
const OTHER: usize = 4;
/// Where the "Newest models" row is.
const NEWEST: usize = MODELS.len() - 1;

/// How hard Claude thinks: (level for --effort, what it means).
pub(crate) const EFFORTS: [(&str, &str); 5] = [
    ("low", "quick answers, fewest tokens"),
    ("medium", "thinks a bit more"),
    ("high", "thinks hard"),
    ("xhigh", "thinks very hard, slow"),
    ("max", "thinks hardest, slowest, most tokens"),
];

/// The first words Claude gets with every question.
const INSTRUCTION: &str = "You help a Rust beginner inside their Rust terminal. Look at the screen and their files, \
     point out the issues simply, and help them fix them step by step without writing whole programs for them unless asked. Don't use emojis, only the ❓ described below. \
     If they ask you to make or change a project, you may create and edit files: they approve each change. \
     If they ask for agents or subagents, start them: they see what you and the agents say to each other.";

/// Where the chosen model and effort are saved, e.g. C:\Users\you\.velora\settings.txt.
pub(crate) fn settings_path() -> PathBuf {
    data_dir().join("settings.txt")
}

/// A switch (ultracode or fast) is on when its file is in the settings folder.
pub(crate) fn is_on(name: &str) -> bool {
    data_dir().join(name).exists()
}

/// Turns a switch on or off (None flips it) and returns whether it is now on.
pub(crate) fn switch(name: &str, on: Option<bool>) -> io::Result<bool> {
    let file = data_dir().join(name);
    let on = on.unwrap_or(!file.exists());
    if on {
        std::fs::create_dir_all(data_dir())?;
        std::fs::write(&file, "on")?;
    } else if file.exists() {
        std::fs::remove_file(&file)?;
    }
    Ok(on)
}

/// The id of the chat ask carries on, so Claude remembers your earlier questions (newchat forgets it).
pub(crate) fn chat_path() -> PathBuf {
    data_dir().join("chat.txt")
}

/// What the chat had cost after its last answer, as "id dollars". Claude reports the price of the
/// whole chat each time, so the new answer's price is the difference.
fn chat_cost_path() -> PathBuf {
    data_dir().join("chat-cost.txt")
}

/// The price of the newest answer. None when this chat's earlier price was never saved.
fn new_cost(saved: &str, chat: &str, total: f64) -> Option<f64> {
    let (id, before) = saved.trim().split_once(' ')?;
    let before: f64 = before.parse().ok()?;
    (id == chat).then_some(if total >= before { total - before } else { total })
}

/// Where the last known 5-hour and weekly usage is kept, for the `usage` command and Claude mode.
pub(crate) fn usage_path() -> PathBuf {
    data_dir().join("usage.txt")
}

fn save_usage(five: f64, week: f64) -> io::Result<()> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    std::fs::write(usage_path(), format!("{five} {week} {now}"))
}

/// The saved usage as one line, e.g. "5-hour limit 86% · weekly 58% (12 min ago)".
pub(crate) fn usage_line() -> Option<String> {
    let text = std::fs::read_to_string(usage_path()).ok()?;
    let mut numbers = text.split_whitespace().map(|n| n.parse::<f64>().ok());
    let (five, week, when) = (numbers.next()??, numbers.next()??, numbers.next()??);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let minutes = now.saturating_sub(when as u64) / 60;
    Some(format!("5-hour limit {:.0}% · weekly {:.0}% ({minutes} min ago)", five * 100.0, week * 100.0))
}

/// Reads the saved model and effort, as positions in MODELS and EFFORTS.
/// No file yet (or an unknown value): Haiku 5.5 and low, the cheapest.
pub(crate) fn load_settings(path: &Path) -> (usize, usize) {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    // The value of a "key=value" line, e.g. value("effort") gives "low".
    let value = |key: &str| text.lines().find_map(|line| line.split_once('=').filter(|(k, _)| k.trim() == key).map(|(_, v)| v.trim()));
    // Opus 5.5 and Sonnet 5.5 were replaced by 5.6, so a saved one moves up.
    let saved = match value("model") {
        Some("claude-opus-5-5") => Some("claude-opus-5-6"),
        Some("claude-sonnet-5-5") => Some("claude-sonnet-5-6"),
        other => other,
    };
    let model = MODELS.iter().position(|(_, id)| saved == Some(*id)).unwrap_or(0); // Haiku: quick and cheap
    let effort = EFFORTS.iter().position(|(level, _)| value("effort") == Some(*level)).unwrap_or(0);
    (model, effort)
}

/// Saves the model and effort as two "key=value" lines.
pub(crate) fn save_settings(path: &Path, model: usize, effort: usize) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, format!("model={}\neffort={}\n", MODELS[model].1, EFFORTS[effort].0))
}

/// Who answers: Claude, or Codex (ChatGPT).
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Ai {
    Claude,
    Codex,
}

impl Ai {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Ai::Claude => "Claude",
            Ai::Codex => "Codex",
        }
    }
}

/// Who `ask` goes to in rust mode, and the ChatGPT model you picked: "codex gpt-6-luna".
fn ai_path() -> PathBuf {
    data_dir().join("ai.txt")
}

pub(crate) fn load_ai() -> (Ai, String) {
    read_ai(&std::fs::read_to_string(ai_path()).unwrap_or_default())
}

fn read_ai(text: &str) -> (Ai, String) {
    let mut words = text.trim().split(' ');
    let ai = if words.next() == Some("codex") { Ai::Codex } else { Ai::Claude };
    (ai, words.next().unwrap_or_default().to_string())
}

/// Is there anyone to ask? (Claude, ChatGPT or both)
pub(crate) fn any_ai() -> bool {
    crate::plan::ready() || crate::plan::app() || crate::codex::ready()
}

/// Which choice the picker asks for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Pick {
    Who, // who answers this question (or both): only when you have both
    Model,
    OtherModel, // the older models, opened by the "Other models" row
    ChatGpt,    // the ChatGPT models, only for people with Codex
    Effort,
}

impl Pick {
    /// The rows to choose from: (name, a few words about it).
    pub(crate) fn rows(self) -> Vec<(String, String)> {
        let own = |rows: &[(&str, &str)]| rows.iter().map(|(name, about)| (name.to_string(), about.to_string())).collect::<Vec<_>>();
        match self {
            Pick::Who => own(&[("Claude Code", ""), ("Codex", ""), ("Both", "")]),
            Pick::Model if crate::codex::ready() => [own(&MODELS[..=OTHER]), own(&[("ChatGPT models", "")])].concat(),
            Pick::Model => own(&MODELS[..=OTHER]),
            Pick::OtherModel => own(&MODELS[OTHER + 1..]),
            Pick::ChatGpt => {
                let back = if crate::plan::ready() || crate::plan::app() { own(&[("Claude models", "")]) } else { Vec::new() };
                crate::codex::models().into_iter().map(|model| (model.name, String::new())).chain(back).collect()
            }
            Pick::Effort => own(&EFFORTS),
        }
    }
}

/// The small list shown above the input to choose Claude's model or effort.
pub(crate) struct Picker {
    pub(crate) pick: Pick,
    pub(crate) selected: usize,
    /// ask's question: it is sent once the model and the effort are picked.
    /// None for the `model` and `effort` commands, which only change the default.
    pub(crate) question: Option<String>,
}

/// What one line of Claude's `--output-format stream-json` output says.
#[derive(Debug, PartialEq)]
pub(crate) enum Stream {
    /// A new piece of the answer's text.
    Text(String),
    /// How many tokens Claude wrote in its current message (sent when the message ends).
    Tokens(u64),
    /// Claude starts a new message, e.g. after reading one of your files.
    NextMessage,
    /// Something went wrong; the text says what.
    Failed(String),
    /// The end: all tokens used (read and written) and what it cost in US dollars.
    Cost(u64, f64),
    /// How full your 5-hour and weekly limits are, from 0.0 to 1.0.
    Limits(f64, f64),
    /// The chat's id, so the next question can carry on the same chat.
    Chat(String),
    /// Anything else (start-up info, thinking, tool calls): not shown.
    Other,
}

/// Reads one line of stream-json. Each line is one JSON object; the ones we use look like:
/// {"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"Hi"}}}
/// {"type":"stream_event","event":{"type":"message_delta","usage":{"output_tokens":340}}}
pub(crate) fn read_stream(line: &str) -> Stream {
    if line.trim().is_empty() {
        return Stream::Other;
    }
    let Ok(json) = serde_json::from_str::<serde_json::Value>(line) else {
        return Stream::Failed(line.to_string()); // not JSON: probably an error message, so show it
    };
    let event = &json["event"];
    match (json["type"].as_str(), event["type"].as_str()) {
        // Only text deltas have "text"; thinking and tool-call deltas are skipped.
        (Some("stream_event"), Some("content_block_delta")) => match event["delta"]["text"].as_str() {
            Some(text) => Stream::Text(text.to_string()),
            None => Stream::Other,
        },
        (Some("stream_event"), Some("message_start")) => Stream::NextMessage,
        (Some("stream_event"), Some("message_delta")) => event["usage"]["output_tokens"].as_u64().map_or(Stream::Other, Stream::Tokens),
        (Some("result"), _) if json["is_error"] == true => {
            Stream::Failed(json["result"].as_str().unwrap_or("Claude stopped with an error.").to_string())
        }
        (Some("result"), _) => {
            let usage = &json["usage"];
            let kinds = ["input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens", "output_tokens"];
            let tokens = kinds.iter().filter_map(|kind| usage[*kind].as_u64()).sum();
            Stream::Cost(tokens, json["total_cost_usd"].as_f64().unwrap_or(0.0))
        }
        (Some("system"), _) if json["subtype"] == "init" => match json["session_id"].as_str() {
            Some(id) => Stream::Chat(id.to_string()),
            None => Stream::Other,
        },
        (Some("rate_limit_event"), _) => {
            let windows = &json["rate_limit_info"]["unifiedWindows"];
            match (windows["five_hour"]["utilization"].as_f64(), windows["seven_day"]["utilization"].as_f64()) {
                (Some(five), Some(week)) => Stream::Limits(five, week),
                _ => Stream::Other,
            }
        }
        _ => Stream::Other,
    }
}

/// Counts the tokens Claude wrote, for "↓ 340 tokens". The real count only comes at the end
/// of each message, so until then it guesses from the text: about 4 letters per token.
#[derive(Default)]
pub(crate) struct TokenCount {
    done: u64,     // tokens of the messages that are finished
    reported: u64, // the real count of the current message, once it is sent
    letters: u64,  // letters of text in the current message so far
}

impl TokenCount {
    pub(crate) fn text(&mut self, text: &str) {
        self.letters += text.chars().count() as u64;
    }

    pub(crate) fn reported(&mut self, tokens: u64) {
        self.reported = tokens;
    }

    pub(crate) fn next_message(&mut self) {
        self.done = self.total();
        self.reported = 0;
        self.letters = 0;
    }

    pub(crate) fn total(&self) -> u64 {
        self.done + self.reported.max(self.letters / 4)
    }
}

/// Everything Claude is told: the instruction, your settings, the screen, your notes, then your question.
pub(crate) fn ask_prompt(settings: &str, screen: &str, notes: &str, question: &str, language: &str) -> String {
    let how_to_ask = crate::question::HOW_TO_ASK;
    let instruction = INSTRUCTION.replace("a Rust beginner", &format!("a {language} beginner"));
    let mut prompt = format!("{instruction} {how_to_ask}\n\n{settings}\nThe last lines of their terminal:\n{screen}\n");
    if !notes.trim().is_empty() {
        prompt += &format!("Their project notes ({NOTES}):\n{notes}\n\n");
    }
    prompt + &format!("Their question: {question}\n")
}

/// Where the settings this AI was last told are kept (newchat forgets them).
pub(crate) fn told_path(who: Ai) -> PathBuf {
    data_dir().join(format!("told-{}.txt", who.name().to_lowercase()))
}

/// Which settings are different from last time. The mode, language and model change all the time, so they
/// don't count; and the first time nothing does.
fn changes(before: &str, now: &[String]) -> Vec<String> {
    let quiet = |line: &str| ["Mode ", "Language ", "Model "].iter().any(|word| line.starts_with(word));
    now.iter().filter(|line| !before.is_empty() && !quiet(line) && !before.lines().any(|old| old == *line)).cloned().collect()
}

fn settings_text(settings: &[String], changed: &[String]) -> String {
    let mut text = "Their settings in Velora right now (they change them by typing effort, model, fast, ultracode, theme or remote; \
        Remote Control is a Claude Code chat on this computer that they can use from their phone):\n"
        .to_string();
    settings.iter().for_each(|line| text += &format!("- {line}\n"));
    if !changed.is_empty() {
        text += &format!("New since your last answer: {}. Mention in a few words that you noticed.\n", changed.join(", "));
    }
    text
}

/// The link that opens the Claude app with a question typed in, and as much of the end of the screen as fits.
fn app_link(question: &str, screen: &str) -> String {
    const MOST: usize = 1900; // Windows cuts longer links off
    let link = |text: &str| format!("claude://claude.ai/new?q={}", crate::community::encode(text));
    let mut question = question.to_string();
    while link(&question).len() > MOST {
        question.pop();
    }
    let lines: Vec<&str> = screen.lines().collect();
    let with = |first: usize| link(&format!("{question}\n\nThe end of my terminal:\n{}", lines[first..].join("\n")));
    (0..lines.len()).map(with).find(|link| link.len() <= MOST).unwrap_or_else(|| link(&question))
}

impl App {
    /// Opens the picker. ask passes its question; `model` and `effort` pass None.
    pub(crate) fn open_picker(&mut self, pick: Pick, question: Option<String>) {
        // With codex in charge, "model" means ChatGPT's. There's a row to Claude's in there.
        let pick = match pick {
            Pick::Model if self.picker.is_none() && self.ai() == Ai::Codex => Pick::ChatGpt,
            Pick::Effort if self.ai() == Ai::Claude && crate::plan::app() => Pick::Model, // the free app has no effort
            _ => pick,
        };
        self.open_list(pick, question);
    }

    /// A click on the effort or a model at the bottom right: that model's own list, whoever is in charge.
    pub(crate) fn open_setting(&mut self, pick: Pick) {
        if pick == Pick::Effort { self.open_picker(pick, None) } else { self.open_list(pick, None) }
    }

    fn open_list(&mut self, pick: Pick, question: Option<String>) {
        let selected = match pick {
            Pick::Who => self.ai() as usize, // the one you picked last time
            Pick::ChatGpt => crate::codex::models().iter().position(|model| model.id == self.gpt).unwrap_or(0),
            Pick::Model => self.model.min(OTHER), // an older model is behind the "Other models" row
            Pick::OtherModel => self.model.saturating_sub(OTHER + 1),
            Pick::Effort => self.effort,
        };
        self.picker = Some(Picker { pick, selected, question });
    }

    /// A key pressed while the picker is open: ↑/↓ choose, Enter confirms, Esc cancels.
    pub(crate) fn picker_key(&mut self, key: KeyCode) {
        let Some(mut picker) = self.picker.take() else { return };
        let last = picker.pick.rows().len() - 1;
        match key {
            KeyCode::Up => picker.selected = picker.selected.saturating_sub(1),
            KeyCode::Down => picker.selected = (picker.selected + 1).min(last),
            KeyCode::Esc => return self.say("(cancelled)", Color::DarkGray),
            KeyCode::Enter => {
                let name = picker.pick.rows()[picker.selected].0.clone();
                if crate::plan::locked(&name) {
                    self.say_locked(&name);
                    self.picker = Some(picker); // pick another one
                    return;
                }
                match picker.pick {
                    Pick::Model if picker.selected == OTHER => return self.open_list(Pick::OtherModel, picker.question),
                    Pick::Model if picker.selected > OTHER => return self.open_list(Pick::ChatGpt, picker.question),
                    Pick::OtherModel if OTHER + 1 + picker.selected == NEWEST => return self.open_list(Pick::Model, picker.question),
                    Pick::ChatGpt => match crate::codex::models().into_iter().nth(picker.selected) {
                        None => return self.open_list(Pick::Model, picker.question), // the last row: Claude's models
                        Some(model) => {
                            self.gpt = model.id;
                            self.use_ai(Ai::Codex);
                        }
                    },
                    Pick::Model | Pick::OtherModel => {
                        self.model = if picker.pick == Pick::Model { picker.selected } else { OTHER + 1 + picker.selected };
                        self.use_ai(Ai::Claude);
                    }
                    Pick::Effort => self.effort = picker.selected,
                    Pick::Who if picker.selected == 2 => return self.ask_both(&picker.question.unwrap_or_default()),
                    Pick::Who => self.use_ai(if picker.selected == 0 { Ai::Claude } else { Ai::Codex }),
                }
                // ask chooses the effort next.
                let in_app = self.ai() == Ai::Claude && crate::plan::app();
                if !matches!(picker.pick, Pick::Effort | Pick::Who) && picker.question.is_some() && !in_app {
                    return self.open_list(Pick::Effort, picker.question);
                }
                let who = self.ai();
                let ai = format!("{} {}", self.ai.name().to_lowercase(), self.gpt);
                if let Err(e) = save_settings(&settings_path(), self.model, self.effort).and_then(|_| std::fs::write(ai_path(), ai)) {
                    self.say(&format!("Could not save the settings: {e}"), Color::LightRed);
                }
                return match picker.question {
                    Some(question) => self.ask(&question),
                    None if in_app => self.say(&format!("Your questions open in the Claude app. Pick {} there too.", self.model_name(who)), ACCENT),
                    None => self.say(&format!("{} will use {} with {} effort.", who.name(), self.model_name(who), self.effort_name(who)), ACCENT),
                };
            }
            _ => {}
        }
        self.picker = Some(picker); // still choosing
    }

    /// Who gets your question: the mode you're in decides, and in rust mode the model you picked.
    pub(crate) fn ai(&self) -> Ai {
        match self.mode {
            Mode::Claude => Ai::Claude,
            Mode::Codex => Ai::Codex,
            _ if crate::codex::ready() && (self.ai == Ai::Codex || !(crate::plan::ready() || crate::plan::app())) => Ai::Codex,
            _ => Ai::Claude,
        }
    }

    /// Picking a model of the other AI also moves you out of this one's mode.
    fn use_ai(&mut self, ai: Ai) {
        self.ai = ai;
        if self.mode.is_ai() {
            self.mode = if ai == Ai::Codex { Mode::Codex } else { Mode::Claude };
        }
    }

    pub(crate) fn language(&self) -> &'static str {
        if self.language == Mode::Python { "Python" } else { crate::languages::of(self.language).map_or("Rust", |language| language.name) }
    }

    /// Who the screen is about: the one answering or asking you something, or else who you would ask.
    pub(crate) fn answering(&self) -> Ai {
        if self.asking || self.question.is_some() || self.approval.is_some() { self.asked } else { self.ai() }
    }

    /// The settings Claude or Codex is told with every question, so you never have to explain them.
    pub(crate) fn settings(&self, who: Ai) -> Vec<String> {
        let on = |on: bool| if on { "on" } else { "off" };
        let mut settings = vec![
            format!("Mode is {} mode", self.mode.name()),
            format!("Language is {}", self.language()),
            format!("Model is {} (that is you)", self.model_name(who)),
            format!("Effort is {}", self.effort_name(who)),
            format!("Fast mode is {}", on(is_on("fast"))),
            format!("Theme is {}", self.theme),
        ];
        if who == Ai::Claude {
            settings.push(format!("Ultracode is {}", on(is_on("ultracode"))));
        }
        if crate::plan::ready() {
            settings.push(format!("Remote Control is {}", on(crate::remote::last_known())));
        }
        settings
    }

    /// The settings as text for the question, and the ones you changed since this AI's last answer.
    pub(crate) fn settings_note(&self, who: Ai) -> (String, Vec<String>) {
        let settings = self.settings(who);
        let changed = changes(&std::fs::read_to_string(told_path(who)).unwrap_or_default(), &settings);
        (settings_text(&settings, &changed) + &self.note_about_other(who) + &self.undo.news, changed)
    }

    /// The question is on its way: remember what this AI knows now, and show what it was told is new.
    pub(crate) fn told_settings(&mut self, who: Ai, changed: &[String]) {
        let _ = std::fs::write(told_path(who), self.settings(who).join("\n"));
        self.undo.news.clear();
        if !changed.is_empty() {
            self.say(&format!("{} was told: {}.", who.name(), changed.join(", ")), ACCENT);
        }
    }

    pub(crate) fn model_name(&self, who: Ai) -> String {
        match who {
            Ai::Claude => MODELS[self.model].0.to_string(),
            Ai::Codex => self.gpt_model().map_or("ChatGPT".into(), |model| model.name),
        }
    }

    /// How hard this AI thinks now. ChatGPT gets the closest one its model has.
    pub(crate) fn effort_name(&self, who: Ai) -> String {
        match who {
            Ai::Claude if crate::plan::app() => "free".into(),
            Ai::Claude => EFFORTS[self.effort].0.to_string(),
            Ai::Codex => Some(self.gpt_effort()).filter(|level| !level.is_empty()).unwrap_or("auto".into()),
        }
    }

    pub(crate) fn ask(&mut self, question: &str) {
        self.ask_who(self.ai(), question);
    }

    /// The ask command: with both Claude and Codex here, it first asks which one you want.
    pub(crate) fn ask_either(&mut self, question: &str) {
        if !self.can_pick_who() {
            self.ask(question);
        } else {
            self.open_list(Pick::Who, Some(question.to_string()));
        }
    }

    /// You have both, and you aren't in the mode of one of them.
    pub(crate) fn can_pick_who(&self) -> bool {
        !self.mode.is_ai() && App::has_both()
    }

    pub(crate) fn ask_who(&mut self, ai: Ai, question: &str) {
        if self.works(ai) {
            return self.wait_in_line(ai, question);
        }
        match ai {
            Ai::Claude => self.ask_claude(question),
            Ai::Codex => self.ask_codex(question),
        }
    }

    /// The end of this screen, so "why did that fail?" makes sense to whoever answers.
    pub(crate) fn last_lines(&self) -> String {
        let first = self.lines.len().saturating_sub(100);
        self.lines[first..].iter().map(|(line, _)| format!("{line}\n")).collect()
    }

    fn say_locked(&mut self, model: &str) {
        let message = if crate::plan::app() {
            format!("x {model} needs a paid Claude plan. Free, in the Claude app, you can use Haiku and Sonnet")
        } else {
            format!("x {model} needs Claude Max or Ultra")
        };
        // Trying again doesn't fill the screen with the same line.
        if self.lines.last().is_none_or(|(line, _)| *line != message) {
            self.say(&message, Color::LightRed); // not ERROR: that adds "Ask AI about this"
        }
    }

    /// No paid plan: your question goes to the Claude app, already typed there. You press Enter, and it answers there.
    fn ask_in_app(&mut self, question: &str) {
        let screen = self.last_lines();
        match crate::os::open_link(&app_link(question, &screen)) {
            Ok(_) => self.say(&format!("Your question is in the Claude app now. Pick {} there and press Enter: the answer comes there.", self.model_name(Ai::Claude)), ACCENT),
            Err(e) => self.say(&format!("Could not open the Claude app: {e}"), Color::LightRed),
        }
    }

    /// Runs `claude -p` in the background, in the project folder; its answer streams into the output.
    pub(crate) fn ask_claude(&mut self, question: &str) {
        // Fable can still be the saved model from before, on a bigger plan.
        if crate::plan::locked(MODELS[self.model].0) {
            self.say_locked(MODELS[self.model].0);
            return self.open_list(Pick::Model, Some(question.to_string())); // then it asks with the new one
        }
        if crate::plan::app() {
            return self.ask_in_app(question);
        }
        if !self.make_room(Ai::Claude) {
            return;
        }
        let screen = self.last_lines();
        let notes = std::fs::read_to_string(NOTES).unwrap_or_default();
        // Ultracode is switched on by its keyword in the question.
        let question = if is_on("ultracode") { format!("ultracode {question}") } else { question.to_string() };
        let (settings, changed) = self.settings_note(Ai::Claude);
        let prompt = ask_prompt(&settings, &screen, &notes, &question, self.language());
        // Fast mode is a Claude Code setting; it goes in a file because Windows mangles quotes in arguments.
        let fast = data_dir().join("ask-settings.json");
        let fast_on = is_on("fast") && std::fs::write(&fast, r#"{"fastMode":true}"#).is_ok();
        let folder = match claude_dir() {
            Ok(folder) => folder,
            Err(e) => return self.say(&format!("Could not make a folder for Claude: {e}"), Color::LightRed),
        };
        let start = |program: &Path| {
            let mut claude = Command::new(program);
            // stream-json: one JSON line per event, so the answer and token count arrive live.
            claude.args(["-p", "--output-format", "stream-json", "--verbose", "--include-partial-messages"]);
            // Questions go in as JSON too, so Claude can ask Velora before it changes a file.
            claude.args(["--input-format", "stream-json", "--permission-prompt-tool", "stdio"]);
            claude.args(["--model", MODELS[self.model].1, "--effort", EFFORTS[self.effort].0]);
            // Reading is always allowed; anything else (making or changing a file) asks you first.
            claude.args(["--allowedTools", "Read", "Glob", "Grep", crate::talk::TOOL]);
            // The chat with Codex and the agents of both.
            if let Some(talk) = crate::talk::for_claude().filter(|_| App::has_both()) {
                claude.arg("--mcp-config").arg(talk);
            }
            // Carry on the last chat, so "and why?" makes sense to Claude.
            if let Ok(id) = std::fs::read_to_string(chat_path()) {
                claude.args(["--resume", id.trim()]);
            }
            if fast_on {
                claude.arg("--settings").arg(&fast);
            }
            // Its agents' own messages too, for their pages. (An older Claude Code doesn't know this, and goes on without.)
            claude.env("CLAUDE_CODE_FORWARD_SUBAGENT_TEXT", "1");
            claude.env("FORCE_COLOR", "0").current_dir(&folder);
            crate::runner::spawn(claude)
        };
        // The prompt goes through stdin: as an argument, Windows would mangle its quotes.
        let local = crate::os::claude();
        match start("claude".as_ref()).or_else(|e| if local.exists() { start(&local) } else { Err(e) }) {
            Ok(mut running) => {
                // Say hello (so Claude asks before changes), then the question, as JSON lines.
                running.send_line(r#"{"type":"control_request","request_id":"hello","request":{"subtype":"initialize"}}"#);
                let message = serde_json::json!({"type": "user", "message": {"role": "user", "content": prompt}});
                running.send_line(&message.to_string());
                self.ai_running = Some(running);
                self.told_settings(Ai::Claude, &changed);
                self.start_answer(Ai::Claude, folder.clone());
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => self.say(
                "Claude Code isn't installed (no `claude` command found). Get it from https://claude.com/claude-code",
                Color::LightRed,
            ),
            Err(e) => self.say(&format!("Could not start Claude Code: {e}"), Color::LightRed),
        }
    }

    /// Handles one line of Claude's stream-json output.
    pub(crate) fn stream(&mut self, line: &str) {
        let json: serde_json::Value = serde_json::from_str(line).unwrap_or_default();
        // Claude wants to make or change a file: ask you first (approve.rs).
        if json["type"] == "control_request" && json["request"]["subtype"] == "can_use_tool" {
            let request = &json["request"];
            return self.ask_permission(crate::approve::Approval {
                id: json["request_id"].as_str().unwrap_or("").into(),
                call: request["tool_use_id"].as_str().unwrap_or("").into(),
                who: self.agents.name(request["agent_id"].as_str().unwrap_or("")).unwrap_or("").into(),
                tool: request["tool_name"].as_str().unwrap_or("").into(),
                input: request["input"].clone(),
                ..Default::default()
            });
        }
        // A command is done: see what it changed, before you change something yourself.
        if json["type"] == "user" {
            let results = json["message"]["content"].as_array().into_iter().flatten().filter_map(|part| part["tool_use_id"].as_str());
            results.for_each(|call| self.undo.command_done(call));
        }
        self.claude_agents(&json);
        if json["parent_tool_use_id"].is_string() {
            return; // an agent's own message is not the answer
        }
        // The answer is done: close Claude's input so it ends. Not while its agents work: they report back first.
        if json["type"] == "result"
            && (json["is_error"] == true || !self.agents.working())
            && let Some(running) = &mut self.ai_running
        {
            running.close_input();
        }
        match read_stream(line) {
            Stream::Text(text) => {
                self.tokens.text(&text);
                self.add_answer(&text);
            }
            Stream::Tokens(tokens) => self.tokens.reported(tokens),
            Stream::NextMessage => {
                self.tokens.next_message();
                self.answer_open = false; // a new message starts on a new line
            }
            Stream::Failed(text) => {
                let _ = std::fs::remove_file(chat_path()); // maybe the old chat is gone: start a new one next time
                self.say(&text, Color::LightRed);
            }
            Stream::Chat(id) => {
                if std::fs::read_to_string(chat_path()).map_or(true, |old| old.trim() != id) {
                    let _ = std::fs::write(chat_cost_path(), format!("{id} 0")); // a new chat has cost nothing yet
                }
                let _ = std::fs::write(chat_path(), id);
            }
            Stream::Cost(tokens, total) => {
                let chat = std::fs::read_to_string(chat_path()).unwrap_or_default();
                let saved = std::fs::read_to_string(chat_cost_path()).unwrap_or_default();
                let usd = new_cost(&saved, chat.trim(), total);
                let _ = std::fs::write(chat_cost_path(), format!("{} {total}", chat.trim()));
                // With agents an answer can come in parts, each with its own cost.
                let (before, spent) = self.cost.unwrap_or((0, Some(0.0)));
                self.cost = Some((before + tokens, spent.zip(usd).map(|(a, b)| a + b)));
                self.spent.0 += tokens;
                self.spent.1 += usd.unwrap_or(0.0);
            }
            Stream::Limits(five, week) => {
                let _ = save_usage(five, week);
                self.limits = Some(format!("5h {:.0}% · week {:.0}%", five * 100.0, week * 100.0));
            }
            Stream::Other => {}
        }
    }

    /// Adds a piece of the answer. Pieces end mid-line, so the first part goes on the end of the
    /// last answer line, and each "\n" starts a new line.
    pub(crate) fn add_answer(&mut self, text: &str) {
        for (i, piece) in text.split('\n').enumerate() {
            let piece = piece.replace('\t', "    ");
            let last = self.talk_end().checked_sub(1);
            match last.and_then(|last| self.lines.get_mut(last)) {
                Some((line, color)) if i == 0 && self.answer_open && *color == ANSWER => line.push_str(&piece),
                _ => self.say(&piece, ANSWER),
            }
        }
        self.answer_open = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_stream_json_lines() {
        let text = r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Use \"&mut\"\nhere"}}}"#;
        assert_eq!(read_stream(text), Stream::Text("Use \"&mut\"\nhere".into()));
        let usage = r#"{"type":"stream_event","event":{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":340}}}"#;
        assert_eq!(read_stream(usage), Stream::Tokens(340));
        let start = r#"{"type":"stream_event","event":{"type":"message_start","message":{"usage":{"output_tokens":1}}}}"#;
        assert_eq!(read_stream(start), Stream::NextMessage);
        let thinking = r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":"hmm"}}}"#;
        assert_eq!(read_stream(thinking), Stream::Other);
        assert_eq!(read_stream(r#"{"type":"system","subtype":"init","model":"claude-haiku-5-5"}"#), Stream::Other);
        let done = r#"{"type":"result","is_error":false,"total_cost_usd":0.0032,"usage":{"input_tokens":2,"cache_read_input_tokens":100,"output_tokens":4}}"#;
        assert_eq!(read_stream(done), Stream::Cost(106, 0.0032));
        let limits = r#"{"type":"rate_limit_event","rate_limit_info":{"unifiedWindows":{"five_hour":{"utilization":0.86},"seven_day":{"utilization":0.58}}}}"#;
        assert_eq!(read_stream(limits), Stream::Limits(0.86, 0.58));
        let init = r#"{"type":"system","subtype":"init","session_id":"abc-123"}"#;
        assert_eq!(read_stream(init), Stream::Chat("abc-123".into()));
        assert_eq!(read_stream(r#"{"type":"result","is_error":true,"result":"Bad model"}"#), Stream::Failed("Bad model".into()));
        assert_eq!(read_stream("Error: not logged in"), Stream::Failed("Error: not logged in".into()));
        assert_eq!(read_stream(""), Stream::Other);
    }

    #[test]
    fn an_answer_costs_only_its_own_part() {
        assert_eq!(new_cost("abc 0", "abc", 0.5), Some(0.5)); // a new chat
        assert_eq!(new_cost("abc 0.5", "abc", 0.75), Some(0.25)); // the old 0.5 isn't counted again
        assert_eq!(new_cost("abc 0.5", "abc", 0.25), Some(0.25)); // Claude started counting again
        assert_eq!(new_cost("abc 0.5", "xyz", 0.75), None); // another chat's price
        assert_eq!(new_cost("", "abc", 0.75), None);
    }

    #[test]
    fn counts_tokens() {
        let mut tokens = TokenCount::default();
        tokens.text("12345678"); // 8 letters: a guess of 2 tokens
        assert_eq!(tokens.total(), 2);
        tokens.reported(5); // the real count wins
        assert_eq!(tokens.total(), 5);
        tokens.next_message();
        tokens.text("1234");
        assert_eq!(tokens.total(), 6);
    }

    #[test]
    fn saves_and_loads_settings() {
        let path = std::env::temp_dir().join(format!("velora-settings-test-{}", std::process::id())).join("settings.txt");
        assert_eq!(load_settings(&path), (0, 0)); // no file yet: Haiku, low
        save_settings(&path, 2, 2).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "model=claude-opus-5-6\neffort=high\n");
        assert_eq!(load_settings(&path), (2, 2));
        std::fs::write(&path, "effort = medium\nmodel=claude-fable-5-2\n").unwrap();
        assert_eq!(load_settings(&path), (3, 1)); // any order, spaces allowed
        std::fs::write(&path, "model=claude-opus-5-5\n").unwrap();
        assert_eq!(MODELS[load_settings(&path).0].0, "Opus 5.6"); // replaced by the newer one
        std::fs::write(&path, "model=claude-opus-4-8\n").unwrap();
        assert_eq!(MODELS[load_settings(&path).0].0, "Opus 4.8"); // an older model stays picked
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn notices_changed_settings() {
        let now = ["Mode is codex mode".to_string(), "Theme is ocean".into(), "Remote Control is on".into()];
        assert!(changes("", &now).is_empty()); // the first question: nothing to compare with
        assert_eq!(changes("Mode is rust mode\nTheme is ocean\nRemote Control is off", &now), ["Remote Control is on"]);
        let text = settings_text(&now, &["Remote Control is on".into()]);
        assert!(text.contains("- Mode is codex mode\n") && text.contains("New since your last answer: Remote Control is on."));
        assert!(!settings_text(&now, &[]).contains("New since"));
    }

    #[test]
    fn ask_lets_you_pick_who_answers() {
        let mut app = App::new();
        app.mode = Mode::Rust;
        app.ai = Ai::Claude;
        crate::codex::TEST_READY.set(true);
        app.ask_either("why?");
        let picker = app.picker.as_ref().unwrap();
        assert_eq!((picker.pick, picker.selected, picker.question.as_deref()), (Pick::Who, 0, Some("why?")));
        app.picker_key(KeyCode::Esc); // nobody was asked
        assert!(app.picker.is_none() && app.running.is_none());
        app.ai = Ai::Codex;
        app.ask_either("why?");
        assert_eq!(app.picker.as_ref().unwrap().selected, 1); // it starts on the last one you picked
        crate::codex::TEST_READY.set(false);
    }

    #[test]
    fn without_a_plan_only_haiku_and_sonnet_in_the_app() {
        crate::plan::TEST_READY.set(false);
        crate::plan::TEST_APP.set(true);
        let mut app = App::new();
        (app.mode, app.model) = (Mode::Rust, 2); // Opus, from when you had a plan
        assert!(any_ai() && app.ai() == Ai::Claude);
        app.ask("why?"); // so first you pick another one
        assert_eq!(app.picker.as_ref().unwrap().question.as_deref(), Some("why?"));
        assert!(app.lines.last().unwrap().0.starts_with("x Opus 5.6 needs a paid Claude plan."));
        let open: Vec<_> = MODELS[..=OTHER].iter().map(|(name, _)| *name).filter(|name| !crate::plan::locked(name)).collect();
        assert_eq!(open, ["Haiku 5.5", "Sonnet 5.6"]);
        app.picker = None;
        app.open_picker(Pick::Effort, None);
        assert_eq!(app.picker.as_ref().unwrap().pick, Pick::Model);
        assert_eq!(app.effort_name(Ai::Claude), "free");
        // Everything of Claude Code needs a paid plan.
        for line in ["claude", "remote", "remote off", "ultracode", "agents find bugs", "agents", "effort", "usage", "newchat", "fastmode"] {
            assert!(crate::commands::parse(line).missing().is_some(), "{line}");
            assert!(!crate::commands::shown(line), "{line}");
        }
        assert!(["ask hi", "askclaude hi", "why", "model"].iter().all(|line| crate::commands::parse(line).missing().is_none() && crate::commands::shown(line)));
        crate::plan::TEST_APP.set(false);
        crate::plan::TEST_READY.set(true);
        // The link has your question, and only as much of the screen as fits.
        assert_eq!(app_link("a & b?", ""), "claude://claude.ai/new?q=a%20%26%20b%3F");
        let long = app_link("why?", &"error: \u{1F980}\n".repeat(200));
        assert!(long.len() <= 1900 && long.len() > 1800 && long.contains("terminal"));
        assert!(app_link(&"é".repeat(2000), "x").len() <= 1900);
    }

    #[test]
    fn other_models_opens_the_older_ones() {
        assert_eq!(MODELS[OTHER].0, "Other models");
        // Every row but "Other models" and "Newest models" is a real model id.
        assert!(MODELS.iter().enumerate().all(|(i, (_, id))| (i == OTHER || i == NEWEST) != id.starts_with("claude-")));
        let mut app = App::new();
        app.model = 0;
        app.open_picker(Pick::Model, Some("why?".into()));
        for _ in 0..9 {
            app.picker_key(KeyCode::Down); // stops on the last row, "Other models"
        }
        app.picker_key(KeyCode::Enter);
        assert_eq!(app.picker.as_ref().unwrap().pick, Pick::OtherModel);
        // The 11th row goes back to the newest models, with the question kept.
        for _ in 0..20 {
            app.picker_key(KeyCode::Down);
        }
        assert_eq!(app.picker.as_ref().unwrap().selected, 10);
        app.picker_key(KeyCode::Enter);
        let picker = app.picker.as_ref().unwrap();
        assert_eq!((picker.pick, picker.question.as_deref(), app.model), (Pick::Model, Some("why?"), 0));
        app.open_picker(Pick::OtherModel, Some("why?".into()));
        app.picker_key(KeyCode::Down);
        app.picker_key(KeyCode::Enter); // the question makes it go on to the effort, so nothing is saved
        assert_eq!(MODELS[app.model].0, "Sonnet 5");
        assert_eq!(app.picker.as_ref().unwrap().pick, Pick::Effort);
    }

    #[test]
    fn chatgpt_models_show_only_with_codex() {
        let names = |pick: Pick| pick.rows().into_iter().map(|(name, _)| name).collect::<Vec<_>>();
        assert!(!names(Pick::Model).contains(&"ChatGPT models".to_string()));
        crate::codex::TEST_READY.set(true);
        assert_eq!(names(Pick::ChatGpt), ["GPT-6-Luna", "GPT-5.6-Luna", "Claude models"]);
        let mut app = App::new();
        (app.ai, app.mode) = (Ai::Claude, Mode::Claude);
        app.open_picker(Pick::Model, Some("why?".into()));
        app.picker.as_mut().unwrap().selected = OTHER + 1; // ChatGPT models
        app.picker_key(KeyCode::Enter);
        app.picker.as_mut().unwrap().selected = 1;
        app.picker_key(KeyCode::Enter); // goes on to the effort, so nothing is saved
        assert_eq!((app.gpt.as_str(), app.ai(), app.mode), ("gpt-5.6-luna", Ai::Codex, Mode::Codex));
        assert_eq!(app.model_name(app.ai()), "GPT-5.6-Luna");
        // In codex mode the list opens on ChatGPT's models, and its last row goes to Claude's.
        app.picker = None;
        app.open_picker(Pick::Model, None);
        assert_eq!(app.picker.as_ref().unwrap().pick, Pick::ChatGpt);
        app.picker.as_mut().unwrap().selected = 2;
        app.picker_key(KeyCode::Enter);
        assert_eq!(app.picker.as_ref().unwrap().pick, Pick::Model);
    }

    #[test]
    fn one_effort_for_claude_and_chatgpt() {
        assert_eq!(read_ai("codex gpt-6-luna high\n"), (Ai::Codex, "gpt-6-luna".into())); // 2.1.4 to 2.1.7 saved an effort too
        assert_eq!(read_ai("claude "), (Ai::Claude, "".into()));
        assert_eq!(read_ai(""), (Ai::Claude, "".into()));
        crate::codex::TEST_READY.set(true);
        assert_eq!(Pick::Effort.rows().last().unwrap().0, "max");
        let mut app = App::new();
        (app.mode, app.gpt, app.effort) = (Mode::Codex, "".into(), 4);
        app.open_picker(Pick::Effort, None);
        let picker = app.picker.as_ref().unwrap();
        assert_eq!((picker.pick, picker.selected), (Pick::Effort, 4));
        // The test's ChatGPT model has no max: it gets its highest.
        assert_eq!((app.effort_name(Ai::Claude).as_str(), app.effort_name(Ai::Codex).as_str()), ("max", "high"));
    }

    #[test]
    fn ask_needs_claude_or_chatgpt() {
        let mut app = App::new();
        (app.ai, app.mode) = (Ai::Codex, Mode::Rust);
        assert_eq!(app.ai(), Ai::Claude); // Codex was picked before, but it isn't here now
        crate::codex::TEST_READY.set(true);
        assert_eq!(app.ai(), Ai::Codex);
        app.ai = Ai::Claude;
        crate::plan::TEST_READY.set(false);
        assert_eq!(app.ai(), Ai::Codex); // only ChatGPT
        assert!(any_ai());
        crate::codex::TEST_READY.set(false);
        assert!(!any_ai());
    }

    #[test]
    fn fable_is_locked_on_pro() {
        let mut app = App::new();
        app.model = 0;
        let fable = MODELS.iter().position(|(name, _)| *name == "Fable 5.2").unwrap();
        app.open_picker(Pick::Model, Some("why?".into()));
        app.picker.as_mut().unwrap().selected = fable;
        crate::plan::use_plan("pro");
        app.picker_key(KeyCode::Enter);
        assert!(app.picker.is_some() && app.model == 0); // still choosing, nothing picked
        let said = app.lines.len();
        app.picker_key(KeyCode::Enter);
        assert_eq!((app.lines.last().unwrap().0.as_str(), app.lines.len()), ("x Fable 5.2 needs Claude Max or Ultra", said)); // said once
        crate::plan::use_plan("max");
        app.picker_key(KeyCode::Enter); // goes on to the effort
        assert_eq!(app.model, fable);
        // Saved from a bigger plan: asking opens the list and keeps the question.
        app.picker = None;
        crate::plan::use_plan("pro");
        app.ask_claude("what is a crate?");
        assert_eq!(app.picker.as_ref().unwrap().question.as_deref(), Some("what is a crate?"));
        crate::plan::use_plan("max");
    }

    #[test]
    fn prompt_has_notes_only_when_there_are_some() {
        let prompt = ask_prompt("- Theme is ocean\n", "> run\n", "", "why?", "Rust");
        assert!(prompt.starts_with(INSTRUCTION) && prompt.ends_with("Their question: why?\n"));
        assert!(!prompt.contains("NOTES.md"));
        assert!(ask_prompt("", "", "", "?", "Python").starts_with("You help a Python beginner"));
        assert!(ask_prompt("", "", "- make a game", "next?", "Rust").contains("NOTES.md):\n- make a game"));
    }
}
