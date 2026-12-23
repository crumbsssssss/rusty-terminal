//! Codex (ChatGPT's coding program) in Velora: codex mode, askcodex and the ChatGPT models.
//! Velora talks to `codex app-server`: one line of JSON per message, both ways. That gives the same
//! things Claude has: answers word by word, a card before each change, the chat, and your limits.
//! Everything here is hidden from people who don't have Codex, or aren't signed in to it.

use std::io::{self, BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::Instant;

use ratatui::style::Color;
use serde_json::{Value, json};

use crate::App;
use crate::ask::{Ai, EFFORTS, TokenCount, is_on};
use crate::commands::{NOTES, claude_dir, data_dir};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Model {
    pub(crate) id: String,
    pub(crate) name: String,
    efforts: Vec<String>, // the efforts it knows, from low to high
    fast: Option<String>, // what its fast mode is called, if it has one
}

/// Your ChatGPT plan ("free", "plus", …) and its models. None: no Codex, or not signed in.
static FOUND: Mutex<Option<(String, Vec<Model>)>> = Mutex::new(None);
/// Set when Codex is found for the first time, for a line on the screen.
static NEWS: Mutex<Option<String>> = Mutex::new(None);

#[cfg(test)]
thread_local! { pub(crate) static TEST_READY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }

/// Can the ChatGPT features be shown?
pub(crate) fn ready() -> bool {
    #[cfg(test)]
    return TEST_READY.get();
    #[cfg(not(test))]
    FOUND.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// The ChatGPT models this account can use.
pub(crate) fn models() -> Vec<Model> {
    #[cfg(test)]
    return read_models(&json!([{"id": "gpt-6-luna", "displayName": "GPT-6-Luna", "isDefault": true, "supportedReasoningEfforts": [{"reasoningEffort": "low"}, {"reasoningEffort": "high"}]},
        {"id": "gpt-5.6-luna", "displayName": "GPT-5.6-Luna"}]));
    #[cfg(not(test))]
    FOUND.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|(_, models)| models.clone()).unwrap_or_default()
}

/// Where codex is: on the PATH, or in one of the places its installers use.
pub(crate) fn program() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_default();
    let on_path = crate::os::find("codex");
    let installed = Some(local.join(r"Programs\OpenAI\Codex\bin\codex.exe")).filter(|file| file.is_file());
    // The Codex app keeps each version in its own folder; take the newest.
    let from_app = || {
        std::fs::read_dir(local.join(r"OpenAI\Codex\bin")).ok()?.flatten().map(|dir| dir.path().join("codex.exe")).filter(|file| file.is_file())
            .max_by_key(|file| file.metadata().and_then(|m| m.modified()).ok())
    };
    on_path.or(installed).or_else(from_app)
}

fn hello() -> [Value; 2] {
    let me = json!({"name": "velora", "title": "Velora Terminal", "version": env!("CARGO_PKG_VERSION")});
    [json!({"id": 1, "method": "initialize", "params": {"clientInfo": me}}), json!({"method": "initialized"})]
}

/// Reads model/list's answer: the shown models, the account's usual one first.
fn read_models(list: &Value) -> Vec<Model> {
    let text = |value: &Value| value.as_str().unwrap_or("").to_string();
    let mut models: Vec<&Value> = list.as_array().into_iter().flatten().filter(|m| m["hidden"] != true && m["id"].is_string()).collect();
    models.sort_by_key(|m| m["isDefault"] != true);
    models
        .into_iter()
        .map(|m| Model {
            id: text(&m["id"]),
            name: m["displayName"].as_str().map_or_else(|| text(&m["id"]), str::to_string),
            efforts: m["supportedReasoningEfforts"].as_array().into_iter().flatten().map(|e| text(&e["reasoningEffort"])).collect(),
            fast: m["serviceTiers"].as_array().into_iter().flatten().find(|t| text(&t["name"]).eq_ignore_ascii_case("fast")).map(|t| text(&t["id"])),
        })
        .collect()
}

/// Asks Codex for the plan and the models. Your email comes along too; it is never kept or shown.
fn look() -> Option<(String, Vec<Model>)> {
    let mut codex = Command::new(program()?).arg("app-server").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut input = codex.stdin.take()?;
    for message in hello().into_iter().chain([json!({"id": 2, "method": "account/read", "params": {}}), json!({"id": 3, "method": "model/list", "params": {}})]) {
        writeln!(input, "{message}").ok()?;
    }
    let (mut plan, mut models) = (None, None);
    for line in BufReader::new(codex.stdout.take()?).lines().map_while(Result::ok) {
        let json: Value = serde_json::from_str(&line).unwrap_or_default();
        match json["id"].as_u64() {
            Some(2) => plan = Some(json["result"]["account"]["planType"].as_str().or(json["result"]["account"]["type"].as_str()).map(str::to_string)),
            Some(3) => models = Some(read_models(&json["result"]["data"])),
            _ => {}
        }
        if plan.is_some() && models.is_some() {
            break;
        }
    }
    drop(input); // it ends when its input closes
    let _ = codex.wait();
    Some((plan??, models?)).filter(|(_, models)| !models.is_empty())
}

/// At start, in the background: is Codex here and signed in?
pub(crate) fn check_in_background() {
    std::thread::spawn(|| {
        let found = look();
        let seen = data_dir().join("codex-seen");
        match &found {
            Some((plan, _)) if !seen.exists() => {
                let _ = std::fs::write(&seen, "");
                *NEWS.lock().unwrap_or_else(|e| e.into_inner()) = Some(format!(
                    "✓ Codex is on this computer (ChatGPT plan: {plan}). Shift+Tab gets you codex mode, and model has the ChatGPT models."
                ));
            }
            None => _ = std::fs::remove_file(&seen),
            _ => {}
        }
        *FOUND.lock().unwrap_or_else(|e| e.into_inner()) = found;
    });
}

pub(crate) fn take_news() -> Option<String> {
    NEWS.lock().unwrap_or_else(|e| e.into_inner()).take()
}

pub(crate) fn chat_path() -> PathBuf {
    data_dir().join("codex-chat.txt")
}

fn usage_path() -> PathBuf {
    data_dir().join("codex-usage.txt")
}

/// The limits from the last answer, e.g. "5h 12% · week 40%".
pub(crate) fn usage_line() -> Option<String> {
    std::fs::read_to_string(usage_path()).ok()
}

/// {"primary": {"usedPercent": 12, "windowDurationMins": 300}, …} -> "5h 12% · week 40%".
/// A free plan has one limit for the whole month.
fn read_limits(limits: &Value) -> Option<String> {
    let one = |limit: &Value| {
        let used = limit["usedPercent"].as_f64()?;
        let name = match limit["windowDurationMins"].as_u64()? {
            10080 => "week".into(),
            40320..=44640 => "month".into(),
            minutes if minutes >= 1440 => format!("{} days", minutes / 1440),
            minutes => format!("{}h", minutes.div_ceil(60)),
        };
        Some(format!("{name} {used:.0}%"))
    };
    let parts: Vec<String> = [&limits["primary"], &limits["secondary"]].into_iter().filter_map(one).collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// The question Codex is answering now.
pub(crate) struct Turn {
    prompt: String,
    model: Model,
    effort: String,
    folder: String,
    resuming: bool, // carrying on an old chat; if it is gone, a new one starts
    id: String,     // Codex's name for this answer, once it has started
    chat: String,   // the chat it is in: its agents have others
    tokens: u64,
    changes: Vec<(String, Value)>, // the file changes it announced, by their id, for the Yes/No card
    pub(crate) done: bool,  // it answered, or said what went wrong
    pub(crate) log: String, // the last line of its own log, in case it stops without a word
}

impl Turn {
    /// Opens the chat: the old one, or a new one. Reading is allowed; changing anything asks you first.
    fn open_chat(&self) -> Value {
        let old = std::fs::read_to_string(chat_path()).unwrap_or_default();
        let mut params = json!({"model": self.model.id, "cwd": self.folder, "sandbox": "read-only", "approvalPolicy": "on-request", "approvalsReviewer": "user"});
        if let Some(talk) = crate::talk::for_codex().filter(|_| App::has_both()) {
            params["config"] = talk; // the chat with Claude and the agents of both
        }
        if self.resuming {
            params["threadId"] = json!(old.trim());
            params["excludeTurns"] = json!(true);
        }
        json!({"id": 2, "method": if self.resuming { "thread/resume" } else { "thread/start" }, "params": params})
    }

    fn ask(&self, chat: &str) -> Value {
        let mut params = json!({"threadId": chat, "model": self.model.id, "input": [{"type": "text", "text": self.prompt, "text_elements": []}]});
        if !self.effort.is_empty() {
            params["effort"] = json!(self.effort);
        }
        if let Some(fast) = self.model.fast.as_ref().filter(|_| is_on("fast")) {
            params["serviceTier"] = json!(fast);
        }
        json!({"id": 3, "method": "turn/start", "params": params})
    }
}

/// The effort you picked, or the highest one the model has below it.
fn fitting_effort(efforts: &[String], picked: usize) -> String {
    EFFORTS[..=picked].iter().rev().map(|(level, _)| level.to_string()).find(|level| efforts.contains(level)).or(efforts.first().cloned()).unwrap_or_default()
}

/// Codex's answer to "may I?": an answer to the message with that id.
pub(crate) fn reply(id: &str, allow: bool) -> String {
    let id: Value = serde_json::from_str(id).unwrap_or_default();
    json!({"id": id, "result": {"decision": if allow { "accept" } else { "decline" }}}).to_string()
}

impl App {
    /// The ChatGPT model ask uses: the one you picked, or the account's usual one.
    pub(crate) fn gpt_model(&self) -> Option<Model> {
        let models = models();
        models.iter().find(|m| m.id == self.gpt).or(models.first()).cloned()
    }

    /// The effort Codex gets: the one you picked, or the closest one its model has.
    pub(crate) fn gpt_effort(&self) -> String {
        let efforts = self.gpt_model().map(|model| model.efforts).unwrap_or_default();
        fitting_effort(&efforts, self.effort)
    }

    /// Asks Codex in the background; its answer streams into the output, like Claude's.
    pub(crate) fn ask_codex(&mut self, question: &str) {
        if !self.make_room(Ai::Codex) {
            return;
        }
        let (Some(program), Some(model)) = (program(), self.gpt_model()) else {
            return self.say("x Codex isn't on this computer any more. Open Velora again after you install it.", Color::LightRed);
        };
        let folder = match claude_dir() {
            Ok(folder) => folder,
            Err(e) => return self.say(&format!("Could not make a folder for Codex: {e}"), Color::LightRed),
        };
        let (settings, changed) = self.settings_note(Ai::Codex);
        let notes = std::fs::read_to_string(NOTES).unwrap_or_default();
        let turn = Turn {
            prompt: crate::ask::ask_prompt(&settings, &self.last_lines(), &notes, question, self.language()),
            effort: self.gpt_effort(),
            model,
            folder: folder.display().to_string(),
            resuming: chat_path().exists(),
            id: String::new(),
            chat: String::new(),
            tokens: 0,
            changes: Vec::new(),
            done: false,
            log: String::new(),
        };
        let mut codex = Command::new(program);
        codex.arg("app-server").current_dir(&folder);
        match crate::runner::spawn(codex) {
            Ok(mut running) => {
                hello().into_iter().chain([turn.open_chat()]).for_each(|message| running.send_line(&message.to_string()));
                self.turn = Some(turn);
                self.ai_running = Some(running);
                self.told_settings(Ai::Codex, &changed);
                self.start_answer(Ai::Codex, folder);
            }
            Err(e) => self.say(&format!("Could not start Codex: {e}"), Color::LightRed),
        }
    }

    fn tell_codex(&mut self, message: Value) {
        if let Some(running) = &mut self.ai_running {
            running.send_line(&message.to_string());
        }
    }

    /// Something went wrong: say it, and end Codex.
    fn codex_failed(&mut self, why: &Value) {
        self.turn.iter_mut().for_each(|turn| turn.done = true);
        // Some errors are JSON inside the text; show only their message.
        let text = why.as_str().unwrap_or("Codex stopped with an error.");
        let inner = serde_json::from_str::<Value>(text).ok().and_then(|json| json["error"]["message"].as_str().or(json["detail"].as_str()).map(str::to_string));
        self.say(inner.as_deref().unwrap_or(text), Color::LightRed);
        if let Some(running) = &mut self.ai_running {
            running.close_input();
        }
    }

    /// Handles one line from `codex app-server`.
    pub(crate) fn codex_stream(&mut self, line: &str) {
        let Ok(json) = serde_json::from_str::<Value>(line) else { return };
        let params = &json["params"];
        // An agent has a chat of its own: nothing in there is the answer, or ends it.
        let chat = params["threadId"].as_str().unwrap_or("");
        let main = self.turn.as_ref().is_none_or(|turn| turn.chat.is_empty() || chat.is_empty() || turn.chat == chat);
        if !main && self.codex_agent_chat(chat, json["method"].as_str().unwrap_or(""), params) {
            return;
        }
        let who = self.agents.name(chat).unwrap_or("").to_string();
        let Some(turn) = &mut self.turn else { return };
        let Some(method) = json["method"].as_str() else {
            // An answer to something Velora sent.
            match json["id"].as_u64() {
                Some(2) if json["error"].is_object() && turn.resuming => {
                    turn.resuming = false; // the old chat is gone: start a new one
                    let message = turn.open_chat();
                    self.tell_codex(message);
                }
                Some(2) if json["result"].is_object() => {
                    let chat = json["result"]["thread"]["id"].as_str().unwrap_or("");
                    let _ = std::fs::write(chat_path(), chat);
                    turn.chat = chat.into();
                    let message = turn.ask(chat);
                    self.tell_codex(message);
                }
                Some(3) if json["result"].is_object() => turn.id = json["result"]["turn"]["id"].as_str().unwrap_or("").into(),
                // The last thing asked: your limits. Then Codex can end.
                Some(4) => {
                    if let Some(limits) = read_limits(&json["result"]["rateLimits"]) {
                        let _ = std::fs::write(usage_path(), &limits);
                        self.limits = Some(limits);
                    }
                    if let Some(running) = &mut self.ai_running {
                        running.close_input();
                    }
                }
                _ if json["error"].is_object() => self.codex_failed(&json["error"]["message"]),
                _ => {}
            }
            return;
        };
        match method {
            "item/agentMessage/delta" => {
                let text = params["delta"].as_str().unwrap_or("");
                self.tokens.text(text);
                self.add_answer(text);
            }
            "item/started" | "item/completed" if params["item"]["type"] == "fileChange" => {
                let id = params["item"]["id"].as_str().unwrap_or("").to_string();
                turn.changes.retain(|(old, _)| *old != id);
                turn.changes.push((id, params["item"]["changes"].clone()));
            }
            "item/completed" if params["item"]["type"] == "commandExecution" => self.undo.command_done(params["item"]["id"].as_str().unwrap_or("")),
            "item/started" if params["item"]["type"] == "agentMessage" => {
                self.tokens.next_message();
                self.answer_open = false; // a new message starts on a new line
            }
            "item/started" | "item/completed" if ["collabAgentToolCall", "subAgentActivity"].iter().any(|kind| params["item"]["type"] == *kind) => {
                self.codex_agents(&params["item"], method == "item/completed");
            }
            "turn/started" => turn.id = params["turn"]["id"].as_str().unwrap_or("").into(),
            // Opening an old chat reports its old numbers too, so only this answer's count.
            "thread/tokenUsage/updated" if params["turnId"] == turn.id.as_str() => {
                turn.tokens += params["tokenUsage"]["last"]["totalTokens"].as_u64().unwrap_or(0);
                self.tokens.reported(params["tokenUsage"]["last"]["outputTokens"].as_u64().unwrap_or(0));
                self.cost = Some((turn.tokens, None)); // ChatGPT plans have no price per answer
            }
            "turn/completed" if params["turn"]["status"] == "failed" => {
                self.count_tokens();
                self.codex_failed(&params["turn"]["error"]["message"]);
            }
            "turn/completed" => {
                turn.done = true;
                self.count_tokens();
                self.tell_codex(json!({"id": 4, "method": "account/rateLimits/read"}));
            }
            "item/fileChange/requestApproval" => {
                let changes = turn.changes.iter().find(|(id, _)| params["itemId"] == id.as_str()).map(|(_, changes)| changes.clone()).unwrap_or_default();
                self.ask_permission(crate::approve::Approval { id: json["id"].to_string(), who, tool: "FileChange".into(), input: json!({"changes": changes}), ..Default::default() });
            }
            "item/commandExecution/requestApproval" => {
                let input = json!({"command": params["command"], "description": params["reason"]});
                self.ask_permission(crate::approve::Approval { id: json["id"].to_string(), who, call: params["itemId"].as_str().unwrap_or("").into(), tool: "PowerShell".into(), input, ..Default::default() });
            }
            // Codex wants something Velora has no card for: say so, so it goes on without it.
            _ if json["id"] != Value::Null => {
                self.tell_codex(json!({"id": json["id"], "error": {"code": -32601, "message": "Velora can't do this"}}));
            }
            _ => {}
        }
    }

    fn count_tokens(&mut self) {
        self.spent.0 += self.turn.as_ref().map_or(0, |turn| turn.tokens);
    }

    /// Codex mode's full program: Codex itself takes over this window until you type /quit in it.
    pub(crate) fn open_codex(&mut self, terminal: &mut ratatui::DefaultTerminal) -> io::Result<()> {
        if self.busy() || self.ai_busy() {
            return Ok(());
        }
        let Some(program) = program() else { return Ok(()) };
        let note = self.save_log(Ai::Codex, "/quit")?;
        let folder = claude_dir()?;
        let intro = format!("Codex in {}. All of Codex's commands work here. Type /quit to go back.\n", folder.display());
        self.take_over(terminal, "Codex", &intro, None, || {
            Command::new(&program).current_dir(&folder).arg("-c").arg(format!("developer_instructions={note}")).env("COLORTERM", "truecolor").spawn()
        })
    }

    /// Gets the screen ready for a new answer.
    pub(crate) fn start_answer(&mut self, who: Ai, folder: PathBuf) {
        self.asked = who;
        self.ai_folder = folder;
        if self.other.is_some() {
            self.say_name(who); // two answers on the screen: whose is this?
        }
        self.answer_end = self.lines.len();
        self.allow_changes = false;
        self.approvals_waiting.clear();
        let old = std::mem::take(&mut self.agents);
        self.keep_agents(old);
        self.asking = true; // ui.rs shows the "* Thinking…" line until the answer is done
        self.answer_open = false;
        self.tokens = TokenCount::default();
        self.ai_started = Instant::now(); // don't count the time spent in the picker
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn app() -> App {
        let mut app = App::new();
        app.lines.clear();
        app.asked = Ai::Codex;
        app.turn = Some(Turn { prompt: "hi".into(), model: models()[0].clone(), effort: "low".into(), folder: "C:\\x".into(), resuming: false, id: "t1".into(), chat: String::new(), tokens: 0, changes: Vec::new(), done: false, log: String::new() });
        app
    }

    #[test]
    fn shows_an_answer_and_counts_its_tokens() {
        let mut app = app();
        for line in [
            r#"{"method":"item/started","params":{"item":{"type":"agentMessage","id":"m1"}}}"#,
            r#"{"method":"item/agentMessage/delta","params":{"delta":"Use `Ve"}}"#,
            r#"{"method":"item/agentMessage/delta","params":{"delta":"c`.\nIt grows."}}"#,
            r#"{"method":"thread/tokenUsage/updated","params":{"turnId":"old","tokenUsage":{"last":{"totalTokens":900,"outputTokens":9}}}}"#,
            r#"{"method":"thread/tokenUsage/updated","params":{"turnId":"t1","tokenUsage":{"last":{"totalTokens":100,"outputTokens":7}}}}"#,
            r#"{"method":"thread/tokenUsage/updated","params":{"turnId":"t1","tokenUsage":{"last":{"totalTokens":50,"outputTokens":3}}}}"#,
            r#"{"method":"turn/completed","params":{"turn":{"status":"completed"}}}"#,
        ] {
            app.codex_stream(line);
        }
        assert_eq!(app.lines.iter().map(|(line, _)| line.as_str()).collect::<Vec<_>>(), ["Use `Vec`.", "It grows."]);
        assert_eq!((app.cost, app.spent.0), (Some((150, None)), 150)); // the old chat's 900 don't count
    }

    #[test]
    fn asks_before_a_change_and_answers_codex() {
        let mut app = app();
        app.codex_stream(r#"{"method":"item/started","params":{"item":{"type":"fileChange","id":"c1","changes":[{"path":"C:\\x\\src\\main.rs","kind":{"type":"add"},"diff":"fn main() {}\n"}]}}}"#);
        app.codex_stream(r#"{"id":0,"method":"item/fileChange/requestApproval","params":{"itemId":"c1"}}"#);
        let card = app.approval.as_mut().unwrap();
        assert_eq!(card.title(), ("Create file".to_string(), "C:\\x\\src\\main.rs".to_string()));
        assert_eq!(card.show_page(80)[0].0, "+ fn main() {}");
        assert_eq!(reply(&card.id, true), r#"{"id":0,"result":{"decision":"accept"}}"#);
        assert_eq!(reply("\"a\"", false), r#"{"id":"a","result":{"decision":"decline"}}"#);
    }

    #[test]
    fn says_what_went_wrong() {
        let mut app = app();
        app.codex_stream(r#"{"method":"turn/completed","params":{"turn":{"status":"failed","error":{"message":"{\"error\":{\"message\":\"Usage limit reached\"}}"}}}}"#);
        assert_eq!(app.lines.last().unwrap(), &("Usage limit reached".to_string(), Color::LightRed));
    }

    #[test]
    fn reads_limits_and_efforts() {
        let paid = json!({"primary": {"usedPercent": 12, "windowDurationMins": 300}, "secondary": {"usedPercent": 40, "windowDurationMins": 10080}});
        assert_eq!(read_limits(&paid).as_deref(), Some("5h 12% · week 40%"));
        assert_eq!(read_limits(&json!({"primary": {"usedPercent": 1, "windowDurationMins": 43200}, "secondary": null})).as_deref(), Some("month 1%"));
        assert_eq!(read_limits(&json!({})), None);
        let known = ["low".to_string(), "high".to_string()];
        assert_eq!(fitting_effort(&known, 4), "high"); // it has no max
        assert_eq!(fitting_effort(&known, 1), "low");
        assert_eq!(fitting_effort(&[], 1), ""); // then Codex picks
    }
}
