//! Is Claude here? Velora shows its Claude features only to people with Claude Code and a paid
//! Claude plan (Pro, Max or Ultra), and congratulates you when you get one or move up.
//! It asks Claude Code (`claude auth status`) and reads only the plan, never your email.
//! Without a paid plan Claude Code doesn't work, but the Claude app does, with Haiku and Sonnet: then questions open there.

use std::io;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use ratatui::crossterm::event::KeyCode;
use ratatui::style::{Color, Stylize};
use ratatui::text::{Line, Span};

use crate::commands::data_dir;
use crate::ui::{ACCENT, BLUE, TEXT};

static READY: AtomicBool = AtomicBool::new(false);
static PRO: AtomicBool = AtomicBool::new(false);
static IN_APP: AtomicBool = AtomicBool::new(false);
/// What claude-plan.txt says with the Claude app and no paid plan.
pub(crate) const APP: &str = "app";
#[cfg(test)]
thread_local! { pub(crate) static TEST_READY: std::cell::Cell<bool> = const { std::cell::Cell::new(true) }; }
#[cfg(test)]
thread_local! { pub(crate) static TEST_APP: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
/// A plan to congratulate you on, once the check finds you got it (or moved up to it).
static NEWS: Mutex<Option<String>> = Mutex::new(None);

/// Higher is more: no plan 0, Pro (and Team or Enterprise) 1, Max 2, Ultra 3.
fn rank(plan: &str) -> u8 {
    match plan {
        "pro" | "team" | "enterprise" => 1,
        "max" => 2,
        "ultra" => 3,
        _ => 0,
    }
}

/// "max" -> "Claude Max".
pub(crate) fn name(plan: &str) -> String {
    let mut letters = plan.chars();
    let first = letters.next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
    format!("Claude {first}{}", letters.as_str())
}

/// Can the Claude features be shown? (Claude Code is installed and you have a paid plan.)
pub(crate) fn ready() -> bool {
    #[cfg(test)]
    return TEST_READY.get(); // tests and previews show everything
    #[cfg(not(test))]
    READY.load(Ordering::Relaxed)
}

/// No paid plan, but the Claude app is here: questions go there.
pub(crate) fn app() -> bool {
    #[cfg(test)]
    return TEST_APP.get();
    #[cfg(not(test))]
    IN_APP.load(Ordering::Relaxed)
}

/// Claude Pro doesn't include the Fable models: they need Max or Ultra. Without a plan there's only the newest Haiku and Sonnet.
pub(crate) fn locked(model: &str) -> bool {
    (model.starts_with("Fable") && PRO.load(Ordering::Relaxed)) || (app() && ["Fable", "Opus", "Other models"].iter().any(|start| model.starts_with(start)))
}

/// Remembers what this plan can use.
pub(crate) fn use_plan(plan: &str) {
    READY.store(rank(plan) > 0, Ordering::Relaxed);
    PRO.store(plan == "pro", Ordering::Relaxed);
    IN_APP.store(plan == APP, Ordering::Relaxed);
}

fn saved() -> std::path::PathBuf {
    data_dir().join("claude-plan.txt")
}

/// The plan from Claude Code: "pro", "max", "ultra"…, "free" if signed out, "" without Claude Code.
fn current() -> String {
    if !crate::commands::claude_installed() {
        return String::new();
    }
    let local = crate::os::claude();
    let run = |program: &std::path::Path| {
        Command::new(program).args(["auth", "status", "--json"]).stdin(Stdio::null()).stderr(Stdio::null()).output()
    };
    let Ok(out) = run("claude".as_ref()).or_else(|_| run(&local)) else { return String::new() };
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap_or_default();
    match (json["loggedIn"].as_bool(), json["subscriptionType"].as_str()) {
        (Some(true), Some(plan)) => plan.to_lowercase(),
        _ => "free".into(),
    }
}

/// At start: use the plan seen last time at once, then check again in the background.
pub(crate) fn check_in_background() {
    let before = std::fs::read_to_string(saved()).ok().map(|plan| plan.trim().to_string());
    use_plan(before.as_deref().unwrap_or(""));
    std::thread::spawn(move || {
        let mut now = current();
        if rank(&now) == 0 && crate::os::claude_app() {
            now = APP.into();
        }
        use_plan(&now);
        let _ = std::fs::write(saved(), &now);
        // Getting a plan, or moving up, is news (the first time Velora sees your plan too).
        let before = before.as_deref().unwrap_or("");
        if rank(&now) > rank(before) || (now == APP && before != APP) {
            *NEWS.lock().unwrap_or_else(|e| e.into_inner()) = Some(now);
        }
    });
}

pub(crate) fn take_news() -> Option<String> {
    NEWS.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// The congratulations page, with what the plan unlocks in Velora.
pub(crate) fn congratulate(theme: &str, plan: &str) -> io::Result<()> {
    let (title, lines) = congrats_lines(plan);
    crate::setup::page(theme, &title, &lines, &[KeyCode::Enter, KeyCode::Esc]).map(|_| ())
}

/// The page's title and lines.
pub(crate) fn congrats_lines(plan: &str) -> (String, Vec<Line<'static>>) {
    let extra = match plan {
        "ultra" => "the most Claude there is: the biggest limits and the strongest models",
        "max" => "much bigger limits than Pro, so you can ask a lot more",
        _ => "Claude is here to help you learn Rust",
    };
    let benefit = |what: &str, how: &str| {
        Line::from(vec![Span::from("  ✓ ").fg(BLUE), Span::from(format!("{what:<16}")).fg(TEXT).bold(), Span::from(how.to_string()).fg(Color::Rgb(136, 136, 136))])
    };
    let lines = vec![
        Line::from(vec![Span::from("  Congratulations! You have ").fg(TEXT).bold(), Span::from(name(plan)).fg(ACCENT).bold(), Span::from(" 🎉").fg(TEXT)]),
        Line::from(format!("  That's {extra}. Everything below is now on in Velora:")).fg(Color::Rgb(136, 136, 136)),
        Line::from(""),
        benefit("ask", "ask Claude anything about Rust; it sees your screen"),
        benefit("why", "Claude explains your last error simply"),
        benefit("Ask Claude", "a link under every error"),
        benefit("Questions", "Claude asks you back with cards to click"),
        benefit("Projects", "Claude can make and change files; you approve each one"),
        benefit("claude", "the full Claude Code, inside Velora"),
        benefit("remote", "carry on from your phone or claude.ai"),
        benefit("model, effort", "pick Claude's model and how hard it thinks"),
        Line::from(""),
        Line::from("  Press Enter to start.").fg(Color::Rgb(136, 136, 136)),
    ];
    (format!("Welcome to {}", name(plan)), lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranks_and_names_plans() {
        assert!(rank("ultra") > rank("max") && rank("max") > rank("pro") && rank("pro") > rank("free"));
        assert_eq!(rank(""), 0);
        assert_eq!(name("max"), "Claude Max");
    }
}
