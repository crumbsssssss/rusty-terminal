//! Claude asks before it changes anything. Claude Code sends Velora a "can_use_tool" request
//! (because ask runs it with --permission-prompt-tool stdio); Velora shows a card with the change,
//! and your Yes or No goes back to Claude.

use ratatui::crossterm::event::KeyCode;
use ratatui::style::Color;
use serde_json::{Value, json};

use crate::App;

pub(crate) const OPTIONS: [&str; 3] = ["Yes", "Yes, and allow all changes for this answer", "No"];
const PAGE_LINES: usize = 8;

#[derive(Debug, PartialEq, Default)]
pub(crate) struct Approval {
    pub(crate) id: String,
    pub(crate) call: String, // which tool call it is about: its result comes with the same id
    pub(crate) who: String, // the agent that asks; empty: the AI itself
    pub(crate) tool: String,
    pub(crate) input: Value,
    pub(crate) selected: usize,
    pub(crate) page: usize,  // the part of the change you look at
    pub(crate) pages: usize, // how many there are (set while drawing: it depends on the width)
}

/// Cuts a line into rows that fit, so nothing of a change is hidden behind the card's edge.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let text = text.replace('\t', "    ");
    let (mut rows, mut used) = (vec![String::new()], 0);
    for c in text.chars() {
        let size = if c.is_ascii() { 1 } else { ratatui::text::Span::from(c.to_string()).width() }; // 🦀 takes 2
        if used + size > width && used > 2 {
            rows.push("  ".into());
            used = 2;
        }
        rows.last_mut().unwrap().push(c);
        used += size;
    }
    rows
}

/// A long path from your home folder is shown as ~\...
pub(crate) fn short(path: &str) -> String {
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

    /// The rows of the page you look at, in a card this wide. Also counts the pages.
    pub(crate) fn show_page(&mut self, width: usize) -> Vec<(String, Color)> {
        let rows: Vec<_> = self.preview().into_iter().flat_map(|(text, color)| wrap(&text, width).into_iter().map(move |row| (row, color))).collect();
        self.pages = rows.len().div_ceil(PAGE_LINES).max(1);
        self.page = self.page.min(self.pages - 1);
        let mut page: Vec<_> = rows.into_iter().skip(self.page * PAGE_LINES).take(PAGE_LINES).collect();
        if self.pages > 1 {
            page.resize(PAGE_LINES, (String::new(), Color::Reset)); // the card stays as high on the last page
        }
        page
    }

    /// The change itself: new lines green with +, removed lines red with -.
    pub(crate) fn preview(&self) -> Vec<(String, Color)> {
        let green = Color::Rgb(110, 200, 120);
        let red = Color::Rgb(255, 107, 128);
        match self.tool.as_str() {
            "Write" => self.input["content"].as_str().unwrap_or("").lines().map(|l| (format!("+ {l}"), green)).collect(),
            "Edit" => {
                let old = self.input["old_string"].as_str().unwrap_or("").lines().map(|l| (format!("- {l}"), red));
                let new = self.input["new_string"].as_str().unwrap_or("").lines().map(|l| (format!("+ {l}"), green));
                old.chain(new).collect()
            }
            "Bash" | "PowerShell" => {
                let command = self.input["command"].as_str().unwrap_or("").lines().enumerate();
                command.map(|(i, line)| (format!("{} {line}", if i == 0 { "$" } else { " " }), Color::White)).collect()
            }
            "FileChange" => self
                .changes()
                .iter()
                .flat_map(|change| {
                    // A new file comes as its text; an edit comes as a diff, with + and - already there.
                    let new = change["kind"]["type"] == "add";
                    // More files: say which one the lines are of.
                    let name = (self.changes().len() > 1).then(|| (short(change["path"].as_str().unwrap_or("")), Color::White));
                    let lines = change["diff"].as_str().unwrap_or("").lines().filter(|line| !line.starts_with("@@")).map(move |line| match line.chars().next() {
                        _ if new => (format!("+ {line}"), green),
                        Some('+') => (format!("+ {}", &line[1..]), green),
                        Some('-') => (format!("- {}", &line[1..]), red),
                        _ => (format!(" {line}"), Color::Gray),
                    });
                    name.into_iter().chain(lines)
                })
                .collect(),
            _ => vec![(self.input.to_string(), Color::Gray)],
        }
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
        } else if self.approval.is_some() || self.typing() {
            self.approvals_waiting.push(approval); // one card at a time, and not right under your next key
        } else {
            self.approval = Some(approval);
        }
    }

    /// A key while the card is open: ↑/↓ or 1-3 choose, ←/→ turn the page, Enter answers, Esc says No.
    pub(crate) fn approval_key(&mut self, key: KeyCode) {
        let Some(mut approval) = self.approval.take() else { return };
        match key {
            KeyCode::Up => approval.selected = approval.selected.saturating_sub(1),
            KeyCode::Down | KeyCode::Tab => approval.selected = (approval.selected + 1).min(OPTIONS.len() - 1),
            KeyCode::Left => approval.page = approval.page.saturating_sub(1),
            KeyCode::Right => approval.page = (approval.page + 1).min(approval.pages.max(1) - 1),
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
        if allow {
            self.undo.before_change(&approval, &self.ai_folder, self.running.is_some());
        }
        let (what, target) = approval.title();
        let (mark, color) = if allow { ("✓", crate::ui::BLUE) } else { ("x", crate::ui::ERROR) };
        self.as_ai(|app| app.say(&format!("{mark} {what}: {target}"), color));
        let answer = match self.asked {
            crate::ask::Ai::Claude => reply(&approval.id, allow, &approval.input),
            crate::ask::Ai::Codex => crate::codex::reply(&approval.id, allow),
        };
        if let Some(running) = &mut self.ai_running {
            running.send_line(&answer);
        }
        if !self.approvals_waiting.is_empty() {
            let next = self.approvals_waiting.remove(0);
            self.ask_permission(next);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_a_new_file_and_answers_claude() {
        let content = (1..=20).map(|n| format!("line {n}")).collect::<Vec<_>>().join("\n");
        let mut approval = Approval { id: "r1".into(), tool: "Write".into(), input: json!({"file_path": "C:\\x\\main.rs", "content": content}), ..Default::default() };
        assert_eq!(approval.title().0, "Create or replace file");
        let page = approval.show_page(80);
        assert_eq!((page.len(), page[0].0.as_str(), approval.pages), (PAGE_LINES, "+ line 1", 3));
        approval.page = 9; // the window got wider, so there are fewer pages now
        let page = approval.show_page(80);
        assert_eq!((page.len(), page[3].0.as_str(), approval.page), (PAGE_LINES, "+ line 20", 2));

        // A long command goes on in the next row, whole.
        let mut command = Approval { tool: "PowerShell".into(), input: json!({"command": "abcdefgh🦀i\nj"}), ..Default::default() };
        let rows = command.show_page(8).into_iter().map(|(row, _)| row).collect::<Vec<_>>();
        assert_eq!(rows, ["$ abcdef", "  gh🦀i", "  j"]);

        let yes: Value = serde_json::from_str(&reply("r1", true, &approval.input)).unwrap();
        assert_eq!(yes["response"]["request_id"], "r1");
        assert_eq!(yes["response"]["response"]["behavior"], "allow");
        assert_eq!(yes["response"]["response"]["updatedInput"], approval.input);
        let no: Value = serde_json::from_str(&reply("r1", false, &approval.input)).unwrap();
        assert_eq!(no["response"]["response"]["behavior"], "deny");
    }

    #[test]
    fn two_questions_at_once_wait_for_each_other() {
        let mut app = App::new();
        let ask = |id: &str| Approval { id: id.into(), tool: "Write".into(), input: json!({"file_path": "C:\\velora-no-such\\a.txt"}), ..Default::default() };
        app.ask_permission(ask("a"));
        app.ask_permission(ask("b"));
        app.approval_key(KeyCode::Esc);
        assert_eq!(app.approval.as_ref().unwrap().id, "b");
        app.approval_key(KeyCode::Esc);
        assert!(app.approval.is_none());
    }
}
