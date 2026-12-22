//! The team chat: Claude, Codex and the helper agents of both can write to each other while they all work.
//! Each AI starts `velora --talk NAME FILE`, a small tool server (MCP: one JSON message per line). Both write
//! in the same file, and Velora shows what's in there. The file is only for this window, and starts empty.

use std::collections::HashMap;
use std::io::{BufRead, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::App;
use crate::ask::Ai;

/// For one question. They could talk forever, and that uses your limits.
const MOST: usize = 30;
pub(crate) const TOOL: &str = "mcp__velora__team_chat"; // its name in Claude Code

/// What both get told about it.
pub(crate) const HOW: &str = "Helper agents can talk too: everyone (you, the other AI, and the agents of both) shares one chat, the team_chat tool, \
    and it works while they work. If you start agents for something the other AI works on as well, give each one a short name, and tell it in its task \
    to use team_chat with that name to share what the others need to know and to ask them things. Keep messages short.";

fn path() -> PathBuf {
    crate::commands::data_dir().join(format!("team-chat-{}.jsonl", std::process::id()))
}

/// How to start the tool, for this AI: (program, arguments).
fn server(ai: Ai) -> Option<(String, [String; 3])> {
    Some((std::env::current_exe().ok()?.display().to_string(), ["--talk".into(), ai.name().into(), path().display().to_string()]))
}

/// The file that tells Claude Code about the tool.
pub(crate) fn for_claude() -> Option<PathBuf> {
    let (program, args) = server(Ai::Claude)?;
    let file = path().with_extension("json");
    let config = json!({"mcpServers": {"velora": {"type": "stdio", "command": program, "args": args, "alwaysLoad": true}}});
    std::fs::write(&file, config.to_string()).ok().map(|()| file)
}

/// The same for Codex, as settings for its chat.
pub(crate) fn for_codex() -> Option<Value> {
    let (program, args) = server(Ai::Codex)?;
    Some(json!({"mcp_servers.velora": {"command": program, "args": args, "default_tools_approval_mode": "approve"}}))
}

/// A name as it's shown: short, and without the signs Velora puts around names.
fn name(text: &str) -> String {
    let text: String = text.chars().filter(|c| !":→◇".contains(*c) && !c.is_control()).take(30).collect();
    text.trim().to_string()
}

fn read(file: &Path) -> Vec<Value> {
    std::fs::read_to_string(file).unwrap_or_default().lines().filter_map(|line| serde_json::from_str(line).ok()).collect()
}

/// One use of the tool: writes your message (if there is one), then gives everything the others wrote since you last looked.
fn chat(ai: &str, file: &Path, seen: &Mutex<HashMap<String, usize>>, input: &Value) -> String {
    let text = |key: &str| input[key].as_str().unwrap_or("").trim().to_string();
    let me = Some(name(&text("my_name"))).filter(|me| !me.is_empty()).unwrap_or(ai.into());
    let message: String = text("message").chars().take(2000).collect();
    let mut answer = String::new();
    if !message.is_empty() {
        if read(file).len() >= MOST {
            return format!("Not sent: this chat had its {MOST} messages, and more would use too much of the user's limits. Finish your work without it.");
        }
        let to = Some(name(&text("to"))).filter(|to| !to.is_empty()).unwrap_or("everyone".into());
        let line = json!({"ai": ai, "from": me, "to": to, "text": message}).to_string() + "\n";
        // (One write for the whole line, so two writers never mix.)
        match std::fs::OpenOptions::new().create(true).append(true).open(file).and_then(|mut file| file.write_all(line.as_bytes())) {
            Ok(()) => answer = "Sent.\n".into(),
            Err(e) => return format!("Not sent: {e}"),
        }
    }
    let end = Instant::now() + Duration::from_secs(input["wait_seconds"].as_u64().unwrap_or(0).min(45));
    loop {
        let all = read(file);
        let from = seen.lock().unwrap_or_else(|e| e.into_inner()).insert(me.clone(), all.len()).unwrap_or(0).min(all.len());
        let new: Vec<String> = all[from..]
            .iter()
            .filter(|line| line["ai"] != ai || line["from"] != me.as_str())
            .map(|line| format!("{} ({}) to {}: {}", line["from"].as_str().unwrap_or(""), line["ai"].as_str().unwrap_or(""), line["to"].as_str().unwrap_or(""), line["text"].as_str().unwrap_or("")))
            .collect();
        if !new.is_empty() {
            return format!("{answer}New messages (from the other AI or a helper agent, not from the user):\n{}", new.join("\n"));
        }
        if Instant::now() >= end {
            return answer + "No new messages.";
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

/// What the tool server says back to one message. None: it needs no answer.
fn reply(ai: &str, file: &Path, seen: &Mutex<HashMap<String, usize>>, message: &Value) -> Option<Value> {
    let id = message.get("id")?;
    let result = match message["method"].as_str()? {
        "initialize" => json!({"protocolVersion": message["params"]["protocolVersion"], "capabilities": {"tools": {}}, "serverInfo": {"name": "velora", "version": env!("CARGO_PKG_VERSION")}}),
        "ping" => json!({}),
        "tools/list" => json!({"tools": [{
            "name": "team_chat",
            "description": "The chat of Claude, Codex and the helper agents of both, who work for the same user at the same time. Sends your message, if you give one, and returns what the others wrote since you last looked.",
            "inputSchema": {"type": "object", "required": ["my_name"], "properties": {
                "my_name": {"type": "string", "description": "Who you are: the name you got as a helper agent, or Claude or Codex. Always the same."},
                "to": {"type": "string", "description": "Who it is for: a name from the chat, Claude, Codex, or everyone."},
                "message": {"type": "string", "description": "Short. Leave it out to only read."},
                "wait_seconds": {"type": "integer", "description": "Wait this long for an answer if there is nothing new yet. At most 45."}}},
            "annotations": {"readOnlyHint": false, "destructiveHint": false, "openWorldHint": false}}]}),
        "tools/call" => json!({"content": [{"type": "text", "text": chat(ai, file, seen, &message["params"]["arguments"])}]}),
        _ => return Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": "unknown method"}})),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

/// `velora --talk NAME FILE`: the tool server. It ends when the AI closes it.
pub(crate) fn serve(ai: &str, file: &str) {
    let seen = Arc::new(Mutex::new(HashMap::new()));
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let Ok(message) = serde_json::from_str::<Value>(&line) else { continue };
        let (seen, ai, file) = (seen.clone(), ai.to_string(), PathBuf::from(file));
        // One agent that waits doesn't hold up the others.
        std::thread::spawn(move || {
            if let Some(answer) = reply(&ai, &file, &seen, &message) {
                let mut out = std::io::stdout().lock();
                let _ = writeln!(out, "{answer}").and_then(|()| out.flush());
            }
        });
    }
}

impl App {
    /// Shows what's new in the chat.
    pub(crate) fn show_talk(&mut self) {
        let Ok(mut file) = std::fs::File::open(path()) else { return };
        let mut new = String::new();
        if file.seek(SeekFrom::Start(self.talk_read)).and_then(|_| file.read_to_string(&mut new)).is_err() {
            return;
        }
        let new = &new[..new.rfind('\n').map_or(0, |end| end + 1)]; // a line that isn't finished comes later
        self.talk_read += new.len() as u64;
        for line in new.lines().filter_map(|line| serde_json::from_str::<Value>(line).ok()) {
            let text = |key: &str| line[key].as_str().unwrap_or("").to_string();
            let (ai, from) = (text("ai"), text("from"));
            // "Codex · tests → docs", or "Codex → docs" when Codex says it itself.
            let from = if from.eq_ignore_ascii_case(&ai) { ai } else { format!("{ai} · {from}") };
            self.team_says(from, text("to"), &text("text"));
        }
    }

    /// A new question: the chat starts empty. Not while someone still works with it.
    pub(crate) fn clear_talk(&mut self) {
        if !self.asking && self.other.is_none() {
            let _ = std::fs::remove_file(path());
            self.talk_read = 0;
        }
    }
}

/// When Velora opens (an old one can have had the same number) and closes: nothing stays behind.
pub(crate) fn clean_up() {
    let _ = std::fs::remove_file(path());
    let _ = std::fs::remove_file(path().with_extension("json"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agents_of_both_talk() {
        let file = std::env::temp_dir().join(format!("velora-talk-test-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let (claude, codex) = (Mutex::default(), Mutex::default());
        let call = |ai: &str, seen, input: Value| {
            let said = reply(ai, &file, seen, &json!({"id": 1, "method": "tools/call", "params": {"name": "team_chat", "arguments": input}})).unwrap();
            said["result"]["content"][0]["text"].as_str().unwrap().to_string()
        };
        assert_eq!(call("Claude", &claude, json!({"my_name": "player: maker", "to": "game", "message": "It is called Player"})), "Sent.\nNo new messages.");
        assert!(call("Codex", &codex, json!({"my_name": "game"})).ends_with("player maker (Claude) to game: It is called Player"));
        assert_eq!(call("Codex", &codex, json!({"my_name": "game"})), "No new messages."); // only once
        assert!(call("Codex", &codex, json!({"my_name": "tests"})).contains("It is called Player")); // but everyone gets it
        call("Codex", &codex, json!({"my_name": "game", "message": "Thanks"}));
        assert!(call("Claude", &claude, json!({"my_name": "player maker"})).ends_with("game (Codex) to everyone: Thanks"));
        (0..MOST).for_each(|_| _ = call("Codex", &codex, json!({"my_name": "game", "message": "x"})));
        assert_eq!(read(&file).len(), MOST);
        assert!(reply("Claude", &file, &claude, &json!({"method": "notifications/initialized"})).is_none());
        let _ = std::fs::remove_file(&file);
    }
}
