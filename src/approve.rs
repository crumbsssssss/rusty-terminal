//! Claude asks before it changes anything. Claude Code sends Velora a "can_use_tool" request
//! (because ask runs it with --permission-prompt-tool stdio); Velora shows a card with the change,
//! and your Yes or No goes back to Claude.

use ratatui::crossterm::event::KeyCode;
use ratatui::style::Color;
use serde_json::{Value, json};

use crate::App;

pub(crate) const OPTIONS: [&str; 3] = ["Yes", "Yes, and allow all changes for this answer", "No"];
const PREVIEW_LINES: usize = 8;

#[derive(Debug, PartialEq)]
pub(crate) struct Approval {
    pub(crate) id: String,
    pub(crate) tool: String,
    pub(crate) input: Value,
    pub(crate) selected: usize,
}

/// A long path from your home folder is shown as ~\...
fn short(path: &str) -> String {
    let home = crate::commands::home().display().to_string();
    match path.strip_prefix(&home) {
        Some(rest) => format!("~{rest}"),
        None => path.to_string(),
    }
}

impl Approval {
    /// The card's title and what it changes: "Create file", "~\rust-practice\hello\src\main.rs".
    pub(crate) fn title(&self) -> (String, String) {
        let path = short(self.input["file_path"].as_str().unwrap_or(""));
        match self.tool.as_str() {
            "Write" => ("Create or replace file".into(), path),
            "Edit" | "MultiEdit" => ("Edit file".into(), path),
            "Bash" | "PowerShell" => ("Run a command".into(), self.input["description"].as_str().unwrap_or("").to_string()),
            // Codex: one change can cover a few files.
            "FileChange" => {
                let changes = self.changes();
                let what = match changes.first().map(|change| change["kind"]["type"].as_str().unwrap_or("")) {
                    _ if changes.len() > 1 => "Change files",
                    Some("add") => "Create file",
                    Some("delete") => "Delete file",
                    _ => "Edit file",
                };
                (what.into(), changes.iter().map(|change| short(change["path"].as_str().unwrap_or(""))).collect::<Vec<_>>().join(", "))
            }
            other => (format!("Use {other}"), path),
        }
    }

    fn changes(&self) -> &[Value] {
        self.input["changes"].as_array().map_or(&[], Vec::as_slice)
    }

    /// The change itself, a few lines: new lines green with +, removed lines red with -.
    pub(crate) fn preview(&self) -> Vec<(String, Color)> {
        let green = Color::Rgb(110, 200, 120);
        let red = Color::Rgb(255, 107, 128);
        let mut lines: Vec<(String, Color)> = match self.tool.as_str() {
            "Write" => self.input["content"].as_str().unwrap_or("").lines().map(|l| (format!("+ {l}"), green)).collect(),
            "Edit" => {
                let old = self.input["old_string"].as_str().unwrap_or("").lines().map(|l| (format!("- {l}"), red));
                let new = self.input["new_string"].as_str().unwrap_or("").lines().map(|l| (format!("+ {l}"), green));
                old.chain(new).collect()
            }
            "Bash" | "PowerShell" => vec![(format!("$ {}", self.input["command"].as_str().unwrap_or("")), Color::White)],
            "FileChange" => self
                .changes()
                .iter()
                .flat_map(|change| {
                    // A new file comes as its text; an edit comes as a diff, with + and - already there.
                    let new = change["kind"]["type"] == "add";
                    change["diff"].as_str().unwrap_or("").lines().filter(|line| !line.starts_with("@@")).map(move |line| match line.chars().next() {
                        _ if new => (format!("+ {line}"), green),
                        Some('+') => (format!("+ {}", &line[1..]), green),
                        Some('-') => (format!("- {}", &line[1..]), red),
                        _ => (format!(" {line}"), Color::Gray),
                    })
                })
                .collect(),
            _ => vec![(self.input.to_string().chars().take(200).collect(), Color::Gray)],
        };
        if lines.len() > PREVIEW_LINES {
            let more = lines.len() - PREVIEW_LINES + 1;
            lines.truncate(PREVIEW_LINES - 1);
            lines.push((format!("… {more} more lines"), Color::DarkGray));
        }
        lines
    }
}

/// The answer Claude Code expects on its input, as one line of JSON.
pub(crate) fn reply(id: &str, allow: bool, input: &Value) -> String {
    let answer = if allow {
        json!({"behavior": "allow", "updatedInput": input})
    } else {
        json!({"behavior": "deny", "message": "The user said no to this change. Ask them what they would like instead."})
    };
    json!({"type": "control_response", "response": {"subtype": "success", "request_id": id, "response": answer}}).to_string()
}

impl App {
    /// Claude wants to change something: ask, unless you allowed all changes for this answer.
    pub(crate) fn ask_permission(&mut self, approval: Approval) {
        if self.allow_changes {
            self.answer_approval(approval, 0);
        } else {
            self.approval = Some(approval);
        }
    }

    /// A key while the card is open: ↑/↓ or 1-3 choose, Enter answers, Esc says No.
    pub(crate) fn approval_key(&mut self, key: KeyCode) {
        let Some(mut approval) = self.approval.take() else { return };
        match key {
            KeyCode::Up => approval.selected = approval.selected.saturating_sub(1),
            KeyCode::Down | KeyCode::Tab => approval.selected = (approval.selected + 1).min(OPTIONS.len() - 1),
            KeyCode::Char(c @ '1'..='3') => return self.answer_approval(approval, c as usize - '1' as usize),
            KeyCode::Enter => {
                let choice = approval.selected;
                return self.answer_approval(approval, choice);
            }
            KeyCode::Esc => return self.answer_approval(approval, 2),
            _ => {}
        }
        self.approval = Some(approval); // still choosing
    }

    /// Sends Yes or No to Claude, and notes it on the screen.
    pub(crate) fn answer_approval(&mut self, approval: Approval, choice: usize) {
        let allow = choice < 2;
        if choice == 1 {
            self.allow_changes = true;
        }
        let (what, target) = approval.title();
        let (mark, color) = if allow { ("✓", crate::ui::BLUE) } else { ("x", crate::ui::ERROR) };
        self.say(&format!("{mark} {what}: {target}"), color);
        let answer = match self.asked {
            crate::ask::Ai::Claude => reply(&approval.id, allow, &approval.input),
            crate::ask::Ai::Codex => crate::codex::reply(&approval.id, allow),
        };
        if let Some(running) = &mut self.running {
            running.send_line(&answer);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_a_new_file_and_answers_claude() {
        let content = (1..=20).map(|n| format!("line {n}")).collect::<Vec<_>>().join("\n");
        let approval = Approval { id: "r1".into(), tool: "Write".into(), input: json!({"file_path": "C:\\x\\main.rs", "content": content}), selected: 0 };
        assert_eq!(approval.title().0, "Create or replace file");
        let preview = approval.preview();
        assert_eq!(preview.len(), PREVIEW_LINES);
        assert_eq!(preview[0].0, "+ line 1");
        assert_eq!(preview.last().unwrap().0, "… 13 more lines");

        let yes: Value = serde_json::from_str(&reply("r1", true, &approval.input)).unwrap();
        assert_eq!(yes["response"]["request_id"], "r1");
        assert_eq!(yes["response"]["response"]["behavior"], "allow");
        assert_eq!(yes["response"]["response"]["updatedInput"], approval.input);
        let no: Value = serde_json::from_str(&reply("r1", false, &approval.input)).unwrap();
        assert_eq!(no["response"]["response"]["behavior"], "deny");
    }
}
