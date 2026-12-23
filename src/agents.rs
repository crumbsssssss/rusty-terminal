//! Helper agents: Claude and Codex can start a few to work next to each other. Velora shows what each one is
//! doing, and what the AI and its agents say to each other. `agents` shows all of that again, uncut.
//! A click on an agent opens its page: its whole chat, what it reads and runs, and what comes out.

use std::time::{Duration, Instant};

use ratatui::style::{Color, Stylize};
use ratatui::text::{Line, Span};
use serde_json::Value;

use crate::App;
use crate::approve::short;
use crate::ask::Ai;
use crate::ui::{ACCENT, ANSWER, BLUE, DIM, ERROR, TEXT, WORK, short_number};

/// Added to what you type after `agents`.
pub(crate) const USE_AGENTS: &str = "Use a few helper agents (subagents) at the same time for this: give each one its own part, \
    let them report back to you, and then tell me the result in simple words. Don't start more than you need.";

#[derive(PartialEq, Clone, Copy)]
enum State {
    Working,
    Done,
    Stopped,
}

pub(crate) struct Agent {
    id: String,
    call: String, // the tool call that started it: Claude marks what the agent does with that
    name: String,
    doing: String, // what it does right now
    state: State,
    started: Instant,
    took: Duration,
    tokens: u64,
    pub(crate) log: Vec<(String, Color)>, // its page: what it was told, said and did
    said: String, // the last thing it said, so its report isn't there twice
}

/// The agents of the last answer.
#[derive(Default)]
pub(crate) struct Agents {
    list: Vec<Agent>,
    talk: Vec<(String, String, String)>, // who said it, to whom, and what
    pub(crate) last_words: Vec<(String, String)>, // Codex: what an agent said last, by its id: its report when it's done
}

const MOST_OUTPUT: usize = 300; // lines of one result on an agent's page
const MOST_LOG: usize = 5000; // lines of the whole page
const MOST_PAST: usize = 30; // agents of older answers whose page still opens

impl Agent {
    fn write(&mut self, text: &str, color: Color) {
        self.log.push((text.replace('\t', "    ").replace('\r', ""), color));
        let extra = self.log.len().saturating_sub(MOST_LOG);
        self.log.drain(..extra);
    }

    /// Someone tells it something: on the grey band, like what you type.
    fn told(&mut self, from: &str, text: &str) {
        self.write(&format!("> {from}: {}", text.trim()), Color::White);
    }

    fn says(&mut self, text: &str) {
        if text.trim().is_empty() || text.trim() == self.said {
            return;
        }
        if self.log.last().is_some_and(|(_, color)| *color == ANSWER) {
            self.write("", Color::Reset); // so it's a new message
        }
        text.trim().lines().for_each(|line| self.write(line, ANSWER));
        self.said = text.trim().to_string();
    }

    /// What a tool gave back.
    fn output(&mut self, text: &str) {
        let count = text.trim_end().lines().count();
        text.trim_end().lines().take(MOST_OUTPUT).for_each(|line| self.write(line, Color::Reset));
        if count > MOST_OUTPUT {
            self.write(&format!("… and {} more lines", count - MOST_OUTPUT), Color::DarkGray);
        }
    }

    /// It uses a tool of Claude Code: which one, on what, and the change it makes.
    fn uses(&mut self, tool: &str, input: &Value) {
        let get = |name: &str| input[name].as_str().unwrap_or("");
        let file = short(get("file_path"));
        let what = match tool {
            "Bash" | "PowerShell" => format!("$ {}", get("command")),
            "Read" | "Write" | "Edit" => format!("{tool} {file}"),
            "Glob" | "Grep" => format!("{tool} {} {}", get("pattern"), short(get("path"))),
            "WebSearch" => format!("Search the web for {}", get("query")),
            "WebFetch" => format!("Open {}", get("url")),
            "SendMessage" => return, // agent_says shows it
            _ => format!("{tool} {input}"),
        };
        what.trim().lines().for_each(|line| self.write(line, WORK));
        let change = crate::approve::Approval { tool: tool.into(), input: input.clone(), ..Default::default() };
        if ["Write", "Edit"].contains(&tool) {
            change.preview().into_iter().for_each(|(line, color)| self.write(&line, color));
        }
    }

    /// (its mark, the mark's colour, "Reading one.rs", " · 12s · 340 tokens")
    fn state(&self, colour: Color) -> (&'static str, Color, &str, String) {
        let (mark, color, time, doing) = match self.state {
            State::Working => ("◆", colour, self.started.elapsed(), self.doing.as_str()),
            State::Done => ("✓", BLUE, self.took, "done"),
            State::Stopped => ("x", ERROR, self.took, "stopped"),
        };
        let mut about = format!(" · {}s", time.as_secs());
        if self.tokens > 0 {
            about += &format!(" · {} tokens", short_number(self.tokens));
        }
        (mark, color, doing, about)
    }

    /// The top of its page.
    pub(crate) fn title(&self) -> Line<'static> {
        let (mark, color, doing, about) = self.state(ACCENT);
        Line::from(vec![
            Span::from("  ← Back (Esc)").fg(BLUE).bold(),
            Span::from(format!("   {mark} ")).fg(color),
            Span::from(self.name.clone()).fg(TEXT).bold(),
            Span::from(format!("  {}{about}", cut(doing, 60))).fg(DIM),
        ])
    }
}

fn cut(text: &str, most: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= most { text } else { text.chars().take(most.saturating_sub(1)).collect::<String>() + "…" }
}

impl Agents {
    pub(crate) fn working(&self) -> bool {
        self.list.iter().any(|agent| agent.state == State::Working)
    }

    /// The answer is over, so nobody works any more.
    pub(crate) fn all_stop(&mut self) {
        for agent in self.list.iter_mut().filter(|agent| agent.state == State::Working) {
            (agent.state, agent.took) = (State::Stopped, agent.started.elapsed());
        }
    }

    /// The agent's name, from its id, the call that started it, or its name.
    pub(crate) fn name(&self, id: &str) -> Option<&str> {
        self.list.iter().find(|agent| !id.is_empty() && [&agent.id, &agent.call, &agent.name].contains(&&id.to_string())).map(|agent| agent.name.as_str())
    }

    fn progress(&mut self, id: &str, doing: &str, tokens: u64) {
        if let Some(agent) = self.list.iter_mut().find(|agent| agent.id == id) {
            if !doing.is_empty() {
                agent.doing = doing.to_string();
            }
            agent.tokens = agent.tokens.max(tokens);
        }
    }

    fn find(&mut self, id: &str) -> Option<&mut Agent> {
        self.list.iter_mut().find(|agent| !id.is_empty() && [&agent.id, &agent.call, &agent.name].contains(&&id.to_string()))
    }

    /// The names in the live list, from its third row on: a click opens that agent's page.
    pub(crate) fn names(&self) -> impl Iterator<Item = &str> {
        self.list.iter().map(|agent| agent.name.as_str())
    }

    /// The live list under "Thinking…".
    pub(crate) fn lines(&self, width: usize, colour: Color) -> Vec<Line<'static>> {
        if self.list.is_empty() {
            return Vec::new();
        }
        let working = self.list.iter().filter(|agent| agent.state == State::Working).count();
        let title = match (working, self.list.len()) {
            (0, all) => format!("  {all} agent{} finished", if all == 1 { "" } else { "s" }),
            (1, _) => "  1 agent is working".into(),
            (some, _) => format!("  {some} agents are working"),
        } + " · click one to see its chat and work";
        let mut lines = vec![Line::from(""), Line::from(title).fg(colour)];
        let wide = self.list.iter().map(|agent| Span::from(cut(&agent.name, 30)).width()).max().unwrap_or(0);
        for agent in &self.list {
            let name = cut(&agent.name, 30);
            let gap = " ".repeat(wide + 2 - Span::from(name.as_str()).width());
            let (mark, color, doing, about) = agent.state(colour);
            let doing = cut(doing, width.saturating_sub(wide + 8 + about.chars().count()).max(8));
            lines.push(Line::from(vec![Span::from(format!("  {mark} ")).fg(color), Span::from(name + &gap).fg(TEXT), Span::from(doing + &about).fg(DIM)]));
        }
        lines
    }
}

impl App {
    /// Someone says something to someone: the AI to an agent, or the other way around.
    fn agent_says(&mut self, from: String, to: String, text: &str) {
        if text.trim().is_empty() {
            return;
        }
        let short = cut(text, 200);
        let more = if short.ends_with('…') { " (type agents to read all of it)" } else { "" };
        self.answer_open = false; // the answer goes on under it
        self.on_their_pages(&from, &to, text);
        self.say(&format!("◆ {from} → {to}: {short}{more}"), ACCENT);
        self.agents.talk.push((from, to, text.trim().to_string()));
    }

    /// The same between the two AIs and the agents of both, in the team chat (talk.rs).
    pub(crate) fn team_says(&mut self, from: String, to: String, text: &str) {
        self.on_their_pages(&from, &to, text);
        let short = cut(text, 200);
        let more = if short.ends_with('…') { " (type agents to read all of it)" } else { "" };
        self.say(&format!("◇ {from} → {to}: {short}{more}"), ACCENT);
        self.agents.talk.push((from, to, text.trim().to_string()));
    }

    /// What someone says is on the pages of both.
    fn on_their_pages(&mut self, from: &str, to: &str, text: &str) {
        if let Some(agent) = self.find_agent(to) {
            agent.told(from, text);
        }
        if let Some(agent) = self.find_agent(from).filter(|agent| agent.said != text.trim()) {
            agent.write(&format!("Tells {to}:"), WORK);
            text.trim().lines().for_each(|line| agent.write(line, Color::Reset));
        }
    }

    /// An agent that works now, of either AI: "player", or "Claude · player".
    fn find_agent(&mut self, name: &str) -> Option<&mut Agent> {
        let name = name.rsplit(" · ").next().unwrap_or(name);
        let other = self.other.as_mut().map(|other| &mut other.agents);
        self.agents.find(name).or_else(|| other?.find(name))
    }

    /// Everyone whose page you can open, the newest first. No two have the same name.
    fn all_agents(&self) -> impl Iterator<Item = &Agent> {
        let other = self.other.iter().flat_map(|other| other.agents.list.iter().rev());
        self.agents.list.iter().rev().chain(other).chain(self.past_agents.iter().rev())
    }

    /// The agent whose page is open.
    pub(crate) fn viewed(&self) -> Option<&Agent> {
        let name = self.viewing.as_ref()?;
        self.all_agents().find(|agent| agent.name == *name)
    }

    /// Opens an agent's page. None: back to your own chat.
    pub(crate) fn view(&mut self, name: Option<String>) {
        (self.viewing, self.scroll, self.drag) = (name, 0, None);
    }

    /// Who a line like "◆ Claude → Read one.rs: …" is about.
    pub(crate) fn agent_in(&self, line: &str) -> Option<String> {
        let line = line.trim_start_matches(['◆', '◇', ' ']);
        let (from, to) = line.split_once(" → ")?;
        let from = from.rsplit(" · ").next().unwrap_or(from); // "Claude · player"
        let is = |agent: &&Agent| agent.name == from || to.strip_prefix(agent.name.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with(':'));
        self.all_agents().find(is).map(|agent| agent.name.clone())
    }

    /// A new answer has agents of its own. You can still look at these.
    pub(crate) fn keep_agents(&mut self, agents: Agents) {
        self.past_agents.extend(agents.list);
        let extra = self.past_agents.len().saturating_sub(MOST_PAST);
        self.past_agents.drain(..extra);
    }

    fn agent_starts(&mut self, id: &str, call: &str, name: &str, from: String, task: &str) {
        if let Some(agent) = self.agents.list.iter_mut().find(|agent| agent.id == id) {
            // It goes on after a new message.
            if agent.state != State::Working {
                (agent.state, agent.started) = (State::Working, Instant::now());
            }
            return;
        }
        // Two with one name: the second one gets a number.
        let taken = |name: &str| self.all_agents().any(|agent| agent.name == name);
        let numbered = |start: &str, first: usize| (first..).map(|i| format!("{start} {i}")).find(|name| !taken(name)).unwrap_or_default();
        let name = match name.trim() {
            "" => numbered("Agent", 1),
            name if taken(name) => numbered(name, 2),
            name => name.to_string(),
        };
        let agent = Agent { id: id.into(), call: call.into(), name: name.clone(), doing: "starting".into(), state: State::Working, started: Instant::now(), took: Duration::ZERO, tokens: 0, log: Vec::new(), said: String::new() };
        self.agents.list.push(agent);
        self.agent_says(from, name, task);
    }

    fn agent_ends(&mut self, id: &str, well: bool, report: &str) {
        let boss = self.asked.name().to_string();
        let Some(agent) = self.agents.list.iter_mut().find(|agent| agent.id == id && agent.state == State::Working) else { return };
        (agent.state, agent.took) = (if well { State::Done } else { State::Stopped }, agent.started.elapsed());
        let name = agent.name.clone();
        self.agent_says(name, boss, if report.trim().is_empty() && !well { "(stopped)" } else { report });
    }

    /// Who is it? An agent, or the AI itself.
    fn who_is(&self, id: &str) -> String {
        self.agents.name(id).unwrap_or(self.asked.name()).to_string()
    }

    /// What Claude Code tells about its agents.
    pub(crate) fn claude_agents(&mut self, json: &Value) {
        let text = |value: &Value| value.as_str().unwrap_or("").to_string();
        let id = text(&json["task_id"]);
        match json["subtype"].as_str() {
            // (Commands that go on in the background are "tasks" too, but not agents.)
            Some("task_started") if json["subagent_type"].is_string() => {
                let from = if json["spawn_depth"].as_u64().unwrap_or(1) > 1 { "An agent".into() } else { self.asked.name().to_string() };
                self.agent_starts(&id, &text(&json["tool_use_id"]), &text(&json["description"]), from, &text(&json["prompt"]));
            }
            Some("task_progress") => self.agents.progress(&id, &text(&json["description"]), json["usage"]["total_tokens"].as_u64().unwrap_or(0)),
            Some("task_notification") => {
                self.agents.progress(&id, "", json["usage"]["total_tokens"].as_u64().unwrap_or(0));
                self.agent_ends(&id, json["status"] == "completed", &text(&json["summary"]));
            }
            // A message while they work. An agent's own go on its page.
            _ if json["type"] == "user" => {
                let Some(agent) = self.agents.find(&text(&json["parent_tool_use_id"])) else { return };
                for part in json["message"]["content"].as_array().into_iter().flatten().filter(|part| part["type"] == "tool_result") {
                    agent.output(part["content"].as_str().unwrap_or(""));
                    part["content"].as_array().into_iter().flatten().filter_map(|part| part["text"].as_str()).for_each(|text| agent.output(text));
                }
            }
            _ if json["type"] == "assistant" => {
                if let Some(agent) = self.agents.find(&text(&json["parent_tool_use_id"])) {
                    for part in json["message"]["content"].as_array().into_iter().flatten() {
                        match part["type"].as_str() {
                            Some("text") => agent.says(part["text"].as_str().unwrap_or("")),
                            Some("thinking") => part["thinking"].as_str().unwrap_or("").lines().for_each(|line| agent.write(line, Color::DarkGray)),
                            Some("tool_use") => agent.uses(part["name"].as_str().unwrap_or(""), &part["input"]),
                            _ => {}
                        }
                    }
                }
                for part in json["message"]["content"].as_array().into_iter().flatten().filter(|part| part["name"] == "SendMessage") {
                    let (from, to) = (self.who_is(&text(&json["parent_tool_use_id"])), text(&part["input"]["to"]));
                    let to = if to == "main" { self.asked.name().to_string() } else { self.agents.name(&to).unwrap_or(&to).to_string() };
                    self.agent_says(from, to, &text(&part["input"]["message"]));
                }
            }
            _ => {}
        }
    }

    /// An item of Codex that is about its agents.
    pub(crate) fn codex_agents(&mut self, item: &Value, completed: bool) {
        let text = |value: &Value| value.as_str().unwrap_or("").to_string();
        if item["type"] == "subAgentActivity" {
            let (id, path) = (text(&item["agentThreadId"]), text(&item["agentPath"]));
            let name = path.rsplit('/').next().unwrap_or("").replace('_', " ");
            match item["kind"].as_str() {
                Some("started") => self.agent_starts(&id, "", &name, Ai::Codex.name().into(), ""),
                Some(kind @ ("completed" | "interrupted")) => self.codex_agent_ends(&id, kind == "completed", ""),
                _ => {}
            }
            return;
        }
        if item["type"] != "collabAgentToolCall" || !completed {
            return;
        }
        let (from, prompt) = (self.who_is(&text(&item["senderThreadId"])), text(&item["prompt"]));
        for id in item["receiverThreadIds"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            match item["tool"].as_str() {
                Some("spawnAgent") => self.agent_starts(id, "", "", from.clone(), &prompt),
                Some("sendInput" | "sendMessage" | "followupTask") => {
                    let to = self.who_is(id);
                    self.agent_starts(id, "", "", from.clone(), ""); // it works again
                    self.agent_says(from.clone(), to, &prompt);
                }
                _ => {}
            }
        }
        for (id, state) in item["agentsStates"].as_object().into_iter().flatten() {
            if let Some(status @ ("completed" | "interrupted" | "errored" | "shutdown")) = state["status"].as_str() {
                self.codex_agent_ends(id, status == "completed", &text(&state["message"]));
            }
        }
    }

    fn codex_agent_ends(&mut self, id: &str, well: bool, report: &str) {
        let said = self.agents.last_words.iter().rev().find(|(agent, _)| agent == id).map(|(_, said)| said.clone()).unwrap_or_default();
        self.agent_ends(id, well, if report.trim().is_empty() { &said } else { report });
    }

    /// Something that happened in an agent's own chat. False: it's for everyone, like asking for a change.
    pub(crate) fn codex_agent_chat(&mut self, id: &str, method: &str, params: &Value) -> bool {
        let item = &params["item"];
        if let Some(agent) = self.agents.find(id) {
            let text = |name: &str| item[name].as_str().unwrap_or("");
            match (method, item["type"].as_str()) {
                ("item/started", Some("commandExecution")) => agent.write(&format!("$ {}", text("command")), WORK),
                ("item/completed", Some("commandExecution")) => agent.output(text("aggregatedOutput")),
                ("item/completed", Some("agentMessage")) => agent.says(text("text")),
                ("item/completed", Some("webSearch")) => agent.write(&format!("Search the web for {}", text("query")), WORK),
                ("item/completed", Some("mcpToolCall")) => agent.write(&format!("{} {}", text("tool"), item["arguments"]), WORK),
                ("item/completed", Some("fileChange")) => {
                    let change = crate::approve::Approval { tool: "FileChange".into(), input: item.clone(), ..Default::default() };
                    let (what, files) = change.title();
                    agent.write(&format!("{what} {files}"), WORK);
                    change.preview().into_iter().for_each(|(line, color)| agent.write(&line, color));
                }
                _ => {}
            }
        }
        match (method, item["type"].as_str()) {
            ("item/started" | "item/completed", Some("fileChange")) => return false,
            (method, _) if method.ends_with("requestApproval") => return false,
            ("item/started", Some("commandExecution")) => self.agents.progress(id, &format!("Running {}", item["command"].as_str().unwrap_or("a command")), 0),
            ("item/completed", Some("agentMessage")) => self.agents.last_words.push((id.into(), item["text"].as_str().unwrap_or("").into())),
            ("item/completed", Some("commandExecution")) => self.undo.command_done(item["id"].as_str().unwrap_or("")),
            ("thread/tokenUsage/updated", _) => self.agents.progress(id, "", params["tokenUsage"]["total"]["totalTokens"].as_u64().unwrap_or(0)),
            ("turn/completed", _) => self.codex_agent_ends(id, params["turn"]["status"] == "completed", ""),
            ("item/started" | "item/completed", Some("collabAgentToolCall" | "subAgentActivity")) => self.codex_agents(item, method == "item/completed"),
            _ => {}
        }
        true
    }

    /// The agents command: everything the agents of the last answer said.
    pub(crate) fn show_agents(&mut self) {
        if self.agents.talk.is_empty() {
            return self.say("No agents have worked yet. Type agents and a task, like: agents look for bugs in every file. More agents use more of your limits.", ACCENT);
        }
        for (from, to, text) in self.agents.talk.clone() {
            self.say(&format!("◆ {from} → {to}"), ACCENT); // a click opens the agent's page
            text.lines().for_each(|line| self.say(line, Color::Reset));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn said(app: &App) -> Vec<&str> {
        app.lines.iter().map(|(line, _)| line.as_str()).collect()
    }

    #[test]
    fn shows_what_claude_and_its_agents_say() {
        let mut app = App::new();
        app.lines.clear();
        app.start_answer(Ai::Claude, "x".into());
        let events = [
            json!({"type": "system", "subtype": "task_started", "task_id": "b1", "description": "cargo test"}), // a command, not an agent
            json!({"type": "system", "subtype": "task_started", "task_id": "a1", "tool_use_id": "t1", "description": "Read one.rs", "subagent_type": "Explore", "prompt": "Read one.rs\nand report."}),
            json!({"type": "system", "subtype": "task_progress", "task_id": "a1", "description": "Reading one.rs", "usage": {"total_tokens": 25532}}),
            json!({"type": "assistant", "parent_tool_use_id": null, "message": {"content": [{"type": "tool_use", "name": "SendMessage", "input": {"to": "a1", "message": "Look at main too"}}]}}),
            json!({"type": "assistant", "parent_tool_use_id": "t1", "message": {"content": [{"type": "tool_use", "name": "SendMessage", "input": {"to": "main", "message": "Which main?"}}]}}),
        ];
        events.iter().for_each(|event| app.stream(&event.to_string()));
        assert_eq!(said(&app), ["◆ Claude → Read one.rs: Read one.rs and report.", "◆ Claude → Read one.rs: Look at main too", "◆ Read one.rs → Claude: Which main?"]);
        let lines = app.agents.lines(80, ACCENT);
        assert_eq!(lines[1].to_string(), "  1 agent is working · click one to see its chat and work");
        assert!(lines[2].to_string().starts_with("  ◆ Read one.rs  Reading one.rs · 0s · 25.5k tokens"), "{}", lines[2]);
        app.stream(&json!({"type": "system", "subtype": "task_notification", "task_id": "a1", "status": "completed", "summary": "x ".repeat(400)}).to_string());
        assert!(!app.agents.working() && said(&app)[3].ends_with("… (type agents to read all of it)"));
        app.show_agents();
        assert_eq!(said(&app)[5], "Read one.rs");
        assert_eq!(app.lines.last().unwrap().0.len(), 799); // uncut
    }

    #[test]
    fn an_agents_page_shows_all_its_work() {
        let mut app = App::new();
        app.start_answer(Ai::Claude, "x".into());
        let from_agent = |kind: &str, part: Value| json!({"type": kind, "parent_tool_use_id": "t1", "message": {"content": [part]}});
        let start = json!({"type": "system", "subtype": "task_started", "task_id": "a1", "tool_use_id": "t1", "description": "Read one.rs", "subagent_type": "Explore", "prompt": "Read one.rs"});
        let end = json!({"type": "system", "subtype": "task_notification", "task_id": "a1", "status": "completed", "summary": "It prints hi."});
        let events = [
            start.clone(),
            from_agent("user", json!({"type": "text", "text": "Read one.rs"})), // the task again
            from_agent("assistant", json!({"type": "tool_use", "name": "Read", "input": {"file_path": "one.rs"}})),
            from_agent("user", json!({"type": "tool_result", "content": "1\tfn main() {}"})),
            from_agent("assistant", json!({"type": "text", "text": "It prints hi."})),
            json!({"type": "stream_event", "parent_tool_use_id": "t1", "event": {"type": "content_block_delta", "delta": {"type": "text_delta", "text": "not the answer"}}}),
            end,
        ];
        events.iter().for_each(|event| app.stream(&event.to_string()));
        app.view(app.agent_in("◆ Claude → Read one.rs: Read one.rs"));
        let page: Vec<_> = app.viewed().unwrap().log.iter().map(|(line, _)| line.as_str()).collect();
        assert_eq!(page, ["> Claude: Read one.rs", "Read one.rs", "1    fn main() {}", "It prints hi."]);
        assert!(!said(&app).contains(&"not the answer"));
        // An agent of the other AI asks it something.
        assert!(app.make_room(Ai::Codex));
        app.on_their_pages("Codex · tests", "Read one.rs", "Is it ok?");
        app.on_their_pages("Claude · Read one.rs", "tests", "Yes.");
        let page = &app.viewed().unwrap().log;
        assert_eq!((page[4].0.as_str(), page[5].0.as_str(), page[6].0.as_str()), ("> Codex · tests: Is it ok?", "Tells tests:", "Yes."));
        app.swap_ais();
        assert_eq!(app.agent_in("◇ Claude · Read one.rs → tests: Yes.").as_deref(), Some("Read one.rs"));
        // The next answer's agent gets another name, and the old page still opens.
        app.start_answer(Ai::Claude, "x".into());
        app.stream(&start.to_string());
        assert_eq!(app.agents.names().collect::<Vec<_>>(), ["Read one.rs 2"]);
        assert_eq!(app.viewed().unwrap().log.len(), 7);
        app.view(app.agent_in("◆ Claude → Read one.rs 2: Read one.rs"));
        assert_eq!(app.viewed().unwrap().log.len(), 1);
    }

    #[test]
    fn a_codex_agent_never_ends_the_answer() {
        let mut app = crate::codex::tests::app();
        app.start_answer(Ai::Codex, "x".into());
        let events = [
            json!({"id": 2, "result": {"thread": {"id": "main"}}}),
            json!({"method": "item/completed", "params": {"threadId": "main", "item": {"type": "collabAgentToolCall", "tool": "spawnAgent", "senderThreadId": "main", "receiverThreadIds": ["c1"], "prompt": "Count the files", "agentsStates": {}}}}),
            json!({"method": "item/agentMessage/delta", "params": {"threadId": "c1", "delta": "not the answer"}}),
            json!({"method": "item/completed", "params": {"threadId": "c1", "item": {"type": "agentMessage", "text": "There are 3."}}}),
            json!({"method": "turn/completed", "params": {"threadId": "c1", "turn": {"status": "completed"}}}),
            json!({"method": "item/completed", "params": {"threadId": "main", "item": {"type": "collabAgentToolCall", "tool": "wait", "senderThreadId": "main", "receiverThreadIds": ["c1"], "agentsStates": {"c1": {"status": "completed", "message": "There are 3."}}}}}),
            json!({"method": "item/agentMessage/delta", "params": {"threadId": "main", "delta": "3 files."}}),
        ];
        events.iter().for_each(|event| app.codex_stream(&event.to_string()));
        assert_eq!(said(&app), ["◆ Codex → Agent 1: Count the files", "◆ Agent 1 → Codex: There are 3.", "3 files."]);
        assert!(!app.turn.as_ref().unwrap().done);
    }
}
