//! undo: puts your files back how they were before an answer of Claude or Codex changed them; redo makes the
//! change again. A file is remembered right before you say Yes to a change. A command can change anything, so
//! before one runs, the whole project folder is remembered (without target and the like), until it's done.
//! shortcut: only in memory, so it's gone when Velora closes. Save it in ~/.velora if people miss it.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};

use ratatui::style::Color;

use crate::App;
use crate::approve::Approval;
use crate::ui::{ACCENT, BLUE, ERROR};

const MAX_FILES: usize = 5000; // in a folder; more than this is too big to remember
const MAX_FOLDER: u64 = 64 * 1024 * 1024;
const MAX_FILE: u64 = 4 * 1024 * 1024; // a bigger file in it is left alone
const MAX_STEPS: usize = 20;
/// These get made again anyway.
const SKIPPED: [&str; 5] = ["target", ".git", ".venv", "__pycache__", "node_modules"];

/// What's in a file. None: there is no such file.
type Content = Option<Vec<u8>>;

#[derive(Debug)]
struct Change {
    path: PathBuf,
    before: Content,
    after: Content,
}

#[derive(Default)]
pub(crate) struct Undo {
    steps: Vec<Vec<Change>>, // one for each answer that changed files, oldest first
    done: usize,             // how many of them are in your files now; the ones after it can be redone
    // While an answer is busy:
    before: BTreeMap<String, (PathBuf, Content)>,
    // While its commands are running:
    commands: Vec<String>, // which ones
    folder: Option<Folder>,
    // Why undo can't take back what a command changed.
    too_big: bool,
    mixed: bool,
    pub(crate) news: String, // what you undid, for the next question: else Claude thinks its change is still there
}

/// A whole folder, how it was before a command.
struct Folder {
    path: PathBuf,
    files: BTreeMap<String, (PathBuf, Content)>,
    left_alone: BTreeSet<String>, // too big, or could not be read: never touched
}

/// Windows and macOS ignore case in paths. On Linux, Main.rs and main.rs are two files.
fn key(path: &Path) -> String {
    let path = std::path::absolute(path).unwrap_or(path.into()).to_string_lossy().to_string();
    if crate::os::WINDOWS || crate::os::MAC { path.to_lowercase() } else { path }
}

fn read(path: &Path) -> io::Result<Content> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn write(path: &Path, content: &Content) -> io::Result<()> {
    match content {
        Some(bytes) => {
            path.parent().map_or(Ok(()), std::fs::create_dir_all)?;
            std::fs::write(path, bytes)
        }
        None => std::fs::remove_file(path),
    }
}

/// Every file in the folder and its size. None: too many, or together too big.
fn files_in(folder: &Path) -> Option<Vec<(PathBuf, u64)>> {
    let (mut files, mut folders, mut size) = (Vec::new(), vec![folder.to_path_buf()], 0);
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let Ok(kind) = entry.file_type() else { continue }; // (a link to a folder isn't a folder here)
            if kind.is_dir() && !SKIPPED.iter().any(|name| entry.file_name().eq_ignore_ascii_case(name)) {
                folders.push(entry.path());
            } else if kind.is_file() {
                let bytes = entry.metadata().map_or(u64::MAX, |data| data.len());
                size += if bytes > MAX_FILE { 0 } else { bytes };
                files.push((entry.path(), bytes));
            }
        }
        if files.len() + folders.len() > MAX_FILES || size > MAX_FOLDER {
            return None;
        }
    }
    Some(files)
}

impl Undo {
    fn remember(&mut self, path: PathBuf) {
        // The first one counts: how it was before this answer.
        if let Ok(content) = read(&path) {
            self.before.entry(key(&path)).or_insert((path, content));
        }
    }

    fn remember_folder(&mut self, path: &Path) {
        if self.folder.is_some() || self.too_big {
            return;
        }
        let Some(files) = files_in(path) else {
            self.too_big = true;
            return;
        };
        let mut folder = Folder { path: path.to_path_buf(), files: BTreeMap::new(), left_alone: BTreeSet::new() };
        for (path, size) in files {
            match read(&path) {
                Ok(content) if size <= MAX_FILE => _ = folder.files.insert(key(&path), (path, content)),
                _ => _ = folder.left_alone.insert(key(&path)),
            }
        }
        self.folder = Some(folder);
    }

    /// You ran a command of your own. If one of the AI's is busy too, nobody knows who changed what.
    pub(crate) fn you_ran_something(&mut self) {
        self.mixed |= self.folder.is_some();
    }

    /// One of the AI's commands is done: what did it change?
    pub(crate) fn command_done(&mut self, call: &str) {
        let Some(at) = self.commands.iter().position(|open| open == call) else { return };
        self.commands.remove(at);
        let folder = self.folder.as_ref().map(|folder| folder.path.clone());
        self.compare_folder();
        if let (false, Some(folder)) = (self.commands.is_empty(), folder) {
            self.remember_folder(&folder); // another one is still busy
        }
    }

    fn compare_folder(&mut self) {
        let Some(mut folder) = self.folder.take() else { return };
        if self.mixed {
            return;
        }
        match files_in(&folder.path) {
            // A file that wasn't there before is new.
            Some(files) => {
                for (path, _) in files.into_iter().filter(|(path, size)| *size <= MAX_FILE && !folder.left_alone.contains(&key(path))) {
                    folder.files.entry(key(&path)).or_insert((path, None));
                }
            }
            None => self.too_big = true,
        }
        for (key, (path, before)) in folder.files {
            if read(&path).is_ok_and(|now| now != before) {
                self.before.entry(key).or_insert((path, before));
            }
        }
    }

    /// You said Yes to this change: remember what it is about to change.
    pub(crate) fn before_change(&mut self, approval: &Approval, folder: &Path, you_run_something: bool) {
        let input = &approval.input;
        let path = |value: &serde_json::Value| value.as_str().map(|path| folder.join(path)); // (a full path stays as it is)
        match approval.tool.as_str() {
            "Write" | "Edit" | "MultiEdit" | "NotebookEdit" => path(&input["file_path"]).or(path(&input["notebook_path"])).into_iter().for_each(|path| self.remember(path)),
            "FileChange" => {
                for change in input["changes"].as_array().into_iter().flatten() {
                    // An edit can also give the file a new name.
                    path(&change["path"]).into_iter().chain(path(&change["kind"]["move_path"])).for_each(|path| self.remember(path));
                }
            }
            _ => {
                self.commands.push(approval.call.clone());
                self.remember_folder(folder);
                self.mixed |= you_run_something;
            }
        }
    }

    /// The answer is done. Returns how many files it changed, and why there may be more that were not remembered.
    fn finish(&mut self) -> (usize, Option<&'static str>) {
        self.compare_folder(); // a stopped command never said it was done
        self.commands.clear();
        let (too_big, mixed) = (std::mem::take(&mut self.too_big), std::mem::take(&mut self.mixed));
        let changes: Vec<Change> = std::mem::take(&mut self.before)
            .into_values()
            .filter_map(|(path, before)| read(&path).ok().filter(|after| *after != before).map(|after| Change { path, before, after }))
            .collect();
        let count = changes.len();
        if count > 0 {
            self.steps.truncate(self.done); // what you undid before can't be redone on top of this
            self.steps.push(changes);
            if self.steps.len() > MAX_STEPS {
                self.steps.remove(0);
            }
            self.done = self.steps.len();
        }
        let why = if too_big {
            Some("this folder is too big to remember")
        } else {
            mixed.then_some("you ran something at the same time")
        };
        (count, why)
    }

    /// Takes back the newest change (`back`), or makes the last one you took back again.
    /// Returns lines to show; None when there is nothing to take back.
    fn swap(&mut self, back: bool) -> Option<Vec<(String, Color)>> {
        let index = if back { self.done.checked_sub(1)? } else { self.done };
        let (mut put, mut gone, mut yours, mut failed) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for change in self.steps.get(index)? {
            let (from, to) = if back { (&change.after, &change.before) } else { (&change.before, &change.after) };
            let name = short(&change.path);
            // Only when the file is still how the AI (or undo) left it. Your own work after that is never lost.
            let result = match read(&change.path) {
                Ok(now) if now == *to => Ok(()),
                Ok(now) if now == *from => write(&change.path, to),
                Ok(_) => {
                    yours.push(name);
                    continue;
                }
                Err(e) => Err(e),
            };
            match result {
                Ok(()) if to.is_none() => gone.push(name),
                Ok(()) => put.push(name),
                Err(e) => failed.push(format!("{name} ({e})")),
            }
        }
        if failed.is_empty() {
            self.done = if back { index } else { index + 1 }; // else you can try again
        }
        let mut lines = Vec::new();
        let mut line = |start: &str, files: &[String], end: &str, color| {
            if !files.is_empty() {
                let more = if files.len() > 6 { format!(" and {} more", files.len() - 6) } else { String::new() };
                lines.push((format!("{start}{}{more}{end}", files[..files.len().min(6)].join(", ")), color));
            }
        };
        line(if back { "✓ Back how it was: " } else { "✓ Changed again: " }, &put, "", ACCENT);
        line("✓ Deleted: ", &gone, if back { " (new from that answer)" } else { "" }, ACCENT);
        line("Left alone: ", &yours, " (changed after that answer, so your work is safe)", ACCENT);
        line("x Could not change ", &failed, "", ERROR);
        if !put.is_empty() || !gone.is_empty() {
            let files = [put, gone].concat().join(", ");
            self.news += &if back {
                format!("They typed undo, so your change to these files is gone: {files}. Don't make it again unless they ask.\n")
            } else {
                format!("They typed redo, so your change to these files is back: {files}.\n")
            };
        }
        Some(lines)
    }
}

/// A path from the current folder, or from your home folder.
fn short(path: &Path) -> String {
    let here = std::env::current_dir().ok().and_then(|here| path.strip_prefix(here).ok());
    here.map_or_else(|| crate::approve::short(&path.display().to_string()), |path| path.display().to_string())
}

impl App {
    /// An answer is done: did it change files? Then say how to take that back.
    pub(crate) fn offer_undo(&mut self) {
        let (count, why) = self.undo.finish();
        if count > 0 {
            self.say(&format!("  ← Changed {count} file{}. Type undo, or click here, to take that back.", if count == 1 { "" } else { "s" }), BLUE);
        }
        if let Some(why) = why {
            self.say(&format!("  Undo can't take back what its commands changed: {why}."), Color::DarkGray);
        }
    }

    /// The undo and redo commands.
    pub(crate) fn undo(&mut self, back: bool) {
        if self.busy() || self.ai_busy() {
            return;
        }
        match self.undo.swap(back) {
            None if back => self.say("Nothing to undo. It takes back what Claude or Codex changed in your files, until you close Velora.", ACCENT),
            None => self.say("Nothing to redo. It makes a change again after undo.", ACCENT),
            Some(lines) => {
                lines.iter().for_each(|(line, color)| self.say(line, *color));
                self.say(if back { "Type redo if you want that change after all." } else { "Type undo to take it back again." }, ACCENT);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("velora-undo-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(folder.join("src")).unwrap();
        std::fs::create_dir_all(folder.join("target")).unwrap();
        folder
    }
    fn ask(tool: &str, input: serde_json::Value) -> Approval {
        Approval { tool: tool.into(), input, call: "c1".into(), ..Default::default() }
    }
    fn text(path: PathBuf) -> Option<String> {
        std::fs::read_to_string(path).ok()
    }

    #[test]
    fn takes_edits_back_and_makes_them_again() {
        let dir = folder("edits");
        let (old, new) = (dir.join("src").join("main.rs"), dir.join("new.txt"));
        std::fs::write(&old, "one").unwrap();
        let mut undo = Undo::default();
        assert!(undo.swap(true).is_none() && undo.swap(false).is_none());
        // Claude edits a file twice, and makes one. Codex names files from the folder.
        undo.before_change(&ask("Edit", json!({"file_path": old})), &dir, true);
        std::fs::write(&old, "two").unwrap();
        undo.before_change(&ask("FileChange", json!({"changes": [{"path": "SRC/main.rs", "kind": {"type": "update"}}, {"path": "new.txt", "kind": {"type": "add"}}]})), &dir, true);
        std::fs::write(&old, "three").unwrap();
        std::fs::write(&new, "hi").unwrap();
        assert_eq!(undo.finish(), (2, None));
        assert!(undo.swap(true).unwrap().iter().all(|(_, color)| *color == ACCENT));
        assert_eq!((text(old.clone()).as_deref(), text(new.clone())), (Some("one"), None));
        assert!(undo.news.contains("undo"));
        assert!(undo.swap(true).is_none());
        undo.swap(false).unwrap();
        assert_eq!((text(old.clone()).as_deref(), text(new.clone()).as_deref()), (Some("three"), Some("hi")));
        // You worked on it after that: undo leaves it alone, but still takes the other file back.
        std::fs::write(&old, "mine").unwrap();
        assert!(undo.swap(true).unwrap().iter().any(|(line, _)| line.starts_with("Left alone")));
        assert_eq!((text(old).as_deref(), text(new)), (Some("mine"), None));
        // An answer that changed nothing is no step.
        assert_eq!(undo.finish(), (0, None));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn takes_back_what_a_command_did() {
        let dir = folder("command");
        for (name, content) in [("a.txt", "a"), ("b.txt", "b"), ("target/x", "x")] {
            std::fs::write(dir.join(name), content).unwrap();
        }
        let big = dir.join("big.bin");
        std::fs::write(&big, vec![7; MAX_FILE as usize + 1]).unwrap();
        let mut undo = Undo::default();
        undo.before_change(&ask("PowerShell", json!({})), &dir, false);
        std::fs::remove_file(dir.join("a.txt")).unwrap();
        std::fs::write(dir.join("b.txt"), "bb").unwrap();
        std::fs::write(dir.join("src").join("c.txt"), "c").unwrap();
        std::fs::write(dir.join("target/x"), "xx").unwrap();
        undo.command_done("c1");
        std::fs::write(dir.join("src").join("yours.txt"), "you").unwrap(); // made after the command: not its work
        assert_eq!(undo.finish(), (3, None));
        undo.swap(true).unwrap();
        assert_eq!((text(dir.join("a.txt")).as_deref(), text(dir.join("b.txt")).as_deref(), text(dir.join("src").join("c.txt"))), (Some("a"), Some("b"), None));
        assert_eq!(text(dir.join("target/x")).as_deref(), Some("xx")); // left alone
        assert!(big.exists()); // too big to remember is not the same as new
        assert_eq!(text(dir.join("src").join("yours.txt")).as_deref(), Some("you"));
        // You made a project while its command was busy: undo must not take that for the AI's.
        undo.before_change(&ask("PowerShell", json!({})), &dir, false);
        undo.you_ran_something();
        std::fs::write(dir.join("d.txt"), "d").unwrap();
        assert!(matches!(undo.finish(), (0, Some(_))));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
