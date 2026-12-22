//! remote: Claude Code with Remote Control, running in the background (claude --bg), so you stay
//! in Velora and carry on with Claude from your phone or claude.ai. "remote off" stops it.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::commands::{claude_dir, data_dir, home};

/// What to say once starting or stopping is done (it takes a few seconds, so it runs on a thread).
static NEWS: Mutex<Option<(String, bool)>> = Mutex::new(None);

/// Whether it was on the last time Velora looked. Asking Claude Code takes a second, so questions use this.
/// shortcut: a session that ends by itself is only noticed when Velora starts, or when you type remote.
static ON: AtomicBool = AtomicBool::new(false);

pub(crate) fn last_known() -> bool {
    ON.load(Ordering::Relaxed)
}

/// At start, in the background: is it still on from last time?
pub(crate) fn check_in_background() {
    std::thread::spawn(is_on);
}

/// Where the background session's id is kept, so "remote off" knows what to stop.
fn id_path() -> PathBuf {
    data_dir().join("remote-id.txt")
}

/// Is Remote Control on? Asks Claude Code, because the session can be gone (stopped, or its chats
/// deleted) while Velora still has its id; then the id is forgotten, so remote starts a new one.
pub(crate) fn is_on() -> bool {
    let Ok(id) = std::fs::read_to_string(id_path()) else { return false };
    // The list comes first; anything Claude says on its error output comes after it, so read one value.
    let printed = claude(&["agents", "--json"], &home());
    let list: serde_json::Value = printed
        .find('[')
        .and_then(|start| serde_json::Deserializer::from_str(&printed[start..]).into_iter().next()?.ok())
        .unwrap_or_default();
    let running = list.as_array().is_some_and(|sessions| sessions.iter().any(|session| session["id"] == id.trim()));
    if !running {
        let _ = std::fs::remove_file(id_path());
    }
    ON.store(running, Ordering::Relaxed);
    running
}

/// Runs claude with these arguments in `folder`, hidden, and gives back everything it printed.
fn claude(args: &[&str], folder: &Path) -> String {
    let local = home().join(".local").join("bin").join("claude.exe");
    let run = |program: &Path| {
        Command::new(program).args(args).current_dir(folder).stdin(Stdio::null()).output()
    };
    match run("claude".as_ref()).or_else(|_| run(&local)) {
        Ok(out) => format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)),
        Err(e) => e.to_string(),
    }
}

/// The 8-letter id in "backgrounded · ab2b51a8 (idle …)".
fn read_id(printed: &str) -> Option<String> {
    let rest = printed.split("backgrounded").nth(1)?;
    rest.split_whitespace().find(|word| word.len() == 8 && word.chars().all(|c| c.is_ascii_hexdigit())).map(str::to_string)
}

fn tell(text: &str, ok: bool) {
    *NEWS.lock().unwrap_or_else(|e| e.into_inner()) = Some((text.to_string(), ok));
}

pub(crate) fn start() {
    let Ok(folder) = claude_dir() else { return tell("Could not make a folder for Claude.", false) };
    std::thread::spawn(move || {
        let printed = claude(&["--bg", "--remote-control", "Velora Terminal"], &folder);
        match read_id(&printed) {
            Some(id) => {
                let _ = std::fs::write(id_path(), &id);
                ON.store(true, Ordering::Relaxed);
                tell("Remote Control is on. Open claude.ai/code or the Claude app on your phone and pick \"Velora Terminal\". Type remote off to stop it.", true);
            }
            None if printed.contains("not trusted") => {
                tell("Claude doesn't trust this folder yet. Type claude once, say yes to its question, then try remote again.", false)
            }
            None => tell(&format!("Remote Control didn't start: {}", printed.trim()), false),
        }
    });
}

pub(crate) fn stop() {
    let id = std::fs::read_to_string(id_path()).unwrap_or_default();
    let _ = std::fs::remove_file(id_path());
    std::thread::spawn(move || {
        claude(&["stop", id.trim()], &home());
        ON.store(false, Ordering::Relaxed);
        tell("Remote Control is off.", true);
    });
}

pub(crate) fn take_news() -> Option<(String, bool)> {
    NEWS.lock().unwrap_or_else(|e| e.into_inner()).take()
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_the_session_id() {
        let printed = "Starting background service…\nbackgrounded · ab2b51a8 (idle — send a prompt to start)\n  claude agents  list sessions";
        assert_eq!(super::read_id(printed).as_deref(), Some("ab2b51a8"));
        assert_eq!(super::read_id("Workspace not trusted."), None);
    }
}
