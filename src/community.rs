//! The community pages: projects, plugins and extensions other people made, and sending in your own.
//!
//! - A project is a Rust or Python project. It goes into ~\velora-projects, ready to run.
//! - A plugin adds commands to Velora: a folder with a velora-plugin.json.
//! - An extension is a look for Velora: a file of colours, with no code at all.
//!
//! The list is a file in Velora's GitHub repo. Sending one in opens a GitHub issue; Crumbs looks at it,
//! and only what was approved gets into the list, with its fingerprint. Velora checks that fingerprint
//! and scans the zip again on your computer before you can use it.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

use ratatui::crossterm::cursor::MoveTo;
use ratatui::crossterm::execute;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers, MouseEventKind};
use ratatui::layout::Rect;
use ratatui::style::Stylize;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};
use ratatui::{DefaultTerminal, Frame};
use serde_json::{Value, json};

use crate::App;
use crate::commands::{data_dir, desktop, home, zip_folder};
use crate::scan::{Level, Unpacked, sha256, unpack};
use crate::ui::{ACCENT, BLUE, DIM, ERROR, TEXT};

const REPO: &str = "https://github.com/crumbsssssss/velora-terminal";
const LIST: &str = "https://raw.githubusercontent.com/crumbsssssss/velora-terminal/main/community/list.json";
/// Only files people put into a GitHub issue are downloaded.
const FILES: &str = "https://github.com/user-attachments/files/";
const PLUGIN_FILE: &str = "velora-plugin.json";
const THEME_FILE: &str = "velora-theme.txt";
const LONGEST: usize = 300; // letters in a description

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Tab {
    Projects,
    Plugins,
    Extensions,
    Submit,
}

const TABS: [Tab; 4] = [Tab::Projects, Tab::Plugins, Tab::Extensions, Tab::Submit];

impl Tab {
    fn title(self) -> &'static str {
        ["Projects", "Plugins", "Extensions", "Submit yours"][self as usize]
    }

    /// One of them: "project".
    fn one(self) -> &'static str {
        ["project", "plugin", "extension", ""][self as usize]
    }

    pub(crate) fn from_name(name: &str) -> Option<Tab> {
        TABS[..3].iter().copied().find(|tab| tab.one() == name.to_lowercase())
    }
}

/// One thing in the list.
#[derive(Clone, Debug, PartialEq)]
struct Entry {
    kind: Tab,
    title: String,
    description: String,
    author: String,
    url: String,
    sha256: String,
    language: &'static str, // one of LANGUAGES, or nothing if the list doesn't say
}

/// Which language you use it in. Plugins and extensions work in every mode.
const LANGUAGES: [&str; 3] = ["Rust", "Python", "any language"];

pub(crate) fn language(folder: &Path, kind: Tab) -> &'static str {
    LANGUAGES[if kind != Tab::Projects { 2 } else if inside(folder).join("Cargo.toml").exists() { 0 } else { 1 }]
}

/// Text from other people, made safe to draw: no control letters, one line, not too long.
fn clean(text: &str, longest: usize) -> String {
    let hidden = |c: char| matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    let text: String = text.chars().map(|c| if c.is_whitespace() { ' ' } else { c }).filter(|c| !c.is_control() && !hidden(*c)).collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(longest).collect()
}

/// "My Cool Game!" -> "my-cool-game", for a folder's name.
fn slug(title: &str) -> String {
    let dashed: String = title.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let name = dashed.split('-').filter(|part| !part.is_empty()).collect::<Vec<_>>().join("-");
    let name: String = name.chars().take(40).collect();
    if name.is_empty() { "untitled".into() } else { name }
}

fn read_list(text: &str) -> Option<Vec<Entry>> {
    let json: Value = serde_json::from_str(text).ok()?;
    let entry = |one: &Value| {
        let text = |name: &str| one[name].as_str();
        let url = text("url")?.to_string();
        let rest = url.strip_prefix(FILES)?;
        let good_url = !rest.contains("..") && rest.chars().all(|c| c.is_ascii_alphanumeric() || "/._-".contains(c));
        let entry = Entry {
            kind: Tab::from_name(text("kind")?)?,
            title: clean(text("title")?, 50),
            description: clean(text("description")?, LONGEST),
            author: clean(text("author")?, 40),
            sha256: text("sha256")?.to_lowercase(),
            language: LANGUAGES.into_iter().find(|language| text("language") == Some(*language)).unwrap_or_default(),
            url,
        };
        (good_url && entry.sha256.len() == 64 && !entry.title.is_empty()).then_some(entry)
    };
    Some(json.as_array()?.iter().filter_map(entry).collect())
}

fn curl(url: &str, seconds: &str) -> Command {
    let mut curl = Command::new(crate::os::CURL);
    curl.args(["-s", "-f", "-L", "--proto", "=https", "--proto-redir", "=https", "--max-filesize", "26214400", "--max-time", seconds, "-H", "User-Agent: velora"]);
    curl.arg(url).stdin(Stdio::null()).stderr(Stdio::null());
    curl
}

fn get_list() -> Result<Vec<Entry>, String> {
    let out = curl(LIST, "10").output().map_err(|_| "curl is missing".to_string())?;
    match out.status.code() {
        Some(0) => read_list(&String::from_utf8_lossy(&out.stdout)).ok_or("The list couldn't be read. Try again later.".into()),
        Some(22) => Ok(Vec::new()), // GitHub has no list yet: nobody's thing is in it
        _ => Err("Couldn't reach GitHub. Check your internet.".into()),
    }
}

/// Zips usually have one folder with everything in it: that one, or else the top.
fn inside(dir: &Path) -> PathBuf {
    let entries: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|entry| entry.path()).collect();
    match &entries[..] {
        [only] if only.is_dir() => only.clone(),
        _ => dir.to_path_buf(),
    }
}

/// One command of a plugin: (name, what it does, what it runs).
type PluginCommand = (String, String, String);

/// A plugin's commands. Err says what is wrong with the file.
fn read_plugin(folder: &Path) -> Result<Vec<PluginCommand>, String> {
    let text = std::fs::read_to_string(folder.join(PLUGIN_FILE)).map_err(|_| format!("there's no {PLUGIN_FILE} in it"))?;
    let json: Value = serde_json::from_str(&text).map_err(|e| format!("{PLUGIN_FILE} has a mistake: {e}"))?;
    let commands = json["commands"].as_array().filter(|list| !list.is_empty()).ok_or(format!("{PLUGIN_FILE} has no commands in it"))?;
    commands
        .iter()
        .map(|command| {
            let text = |name: &str| command[name].as_str().map(str::trim).filter(|text| !text.is_empty()).ok_or(format!("every command in {PLUGIN_FILE} needs a \"{name}\""));
            let name = text("name")?.to_string();
            match name_problem(&name) {
                Some(why) => Err(why),
                None => Ok((name, clean(text("about")?, 60), text("run")?.to_string())),
            }
        })
        .collect()
}

/// A word the shell itself knows, like dir, or one that Velora knows by another name.
pub(crate) fn shell_word(name: &str) -> bool {
    [
        "ls", "dir", "cat", "cp", "copy", "mv", "move", "rm", "del", "erase", "rd", "rmdir", "md", "mkdir", "ren", "echo", "type", "man", "ps", "kill", "sleep", "sort", "tee", "where", "select", "start", "set", "history",
        "wget", "curl", "iex", "iwr", "irm", "icm", "gc", "gci", "gm", "sc", "si", "sp", "sls", "ssh", "sudo", "if", "for", "foreach", "while", "function", "return", "param", "pushd", "popd", "chdir", "write", "compare", "diff", "export", "unset", "alias", "eval", "exec", "read", "trap", "test",
        "py", "pip", "python", "npm", "node", "codexmode", "pythonmode", "upgrade", "fast", "source", "colour",
    ]
    .contains(&name)
}

/// Velora's own commands, in every language's mode.
fn our_word(name: &str) -> bool {
    crate::commands::COMMANDS.iter().chain(crate::python::COMMANDS).chain(crate::languages::ALL.iter().flat_map(|language| language.commands)).any(|(command, _, _)| *command == name)
}

/// A program on this computer.
fn installed(name: &str) -> bool {
    !crate::os::WINDOWS && crate::os::find(name).is_some()
        || std::env::var_os("PATH").is_some_and(|path| std::env::split_paths(&path).any(|dir| ["exe", "cmd", "bat", "com", "ps1"].iter().any(|end| dir.join(format!("{name}.{end}")).is_file())))
}

/// While an AI works you can just type to it. So is this line meant for the AI (true), or is it a command?
/// A command starts with a word that Velora or this computer knows. But many of those are normal words too: when the
/// rest reads like a sentence, it's for the AI, like "run it again" or "add a button to it".
pub(crate) fn is_talk(line: &str) -> bool {
    // Any words can come after these.
    let tools = ["ask", "askclaude", "askcodex", "agents", "agent", "note", "search", "cd", "git", "gh", "cargo", "rustc", "rustup", "npm", "node", "pip", "py", "echo", "ssh", "sudo", "man"];
    // Programs with a normal word as their name.
    let words = [
        "find", "more", "print", "change", "make", "time", "choice", "label", "replace", "clip", "expand", "look", "who", "which", "yes", "split", "join", "open", "file", "cut", "date", "at", "as", "apply", "convert", "query", "format", "mode",
        "compact", "recover", "control", "reset", "watch", "view", "link", "users", "last", "wait", "stat", "head", "tail", "top", "free", "true", "false", "say", "script", "fold", "paste", "install", "comm", "whatis", "whereis", "calc",
    ];
    let line = line.trim();
    let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    let name = word.trim_end_matches([',', '.', '!', '?', ':']).to_lowercase();
    // .\game.exe, $x, C:\game.exe, and PowerShell's own like Get-Date
    let verb = name.split_once('-').is_some_and(|(verb, _)| ["get", "set", "new", "remove", "start", "stop", "copy", "move", "rename", "test", "select", "where", "sort", "write", "out", "invoke", "clear", "import", "export", "measure"].contains(&verb));
    if line.is_empty() || word.starts_with(['/', '.', '$', '&', '~']) || word.contains('\\') || verb || tools.contains(&name.as_str()) {
        return false;
    }
    let plain = |word: &&str| word.trim_end_matches([',', '.', '!', '?', ':', ')']).chars().all(|c| c.is_alphabetic() || "'’".contains(c));
    let rest: Vec<&str> = rest.split_whitespace().collect();
    let sentence = !rest.iter().any(|word| word.starts_with('-')) && rest.iter().filter(|word| plain(word)).count() >= 2
        || matches!(rest[..], [one] if ["it", "that", "this", "them", "again", "please", "not", "me", "everything", "now"].contains(&one.trim_end_matches(['.', '!', '?'])));
    if our_word(&name) || shell_word(&name) || plugin_command(&name, "").is_some() {
        return sentence;
    }
    !installed(&name) || (sentence && words.contains(&name.as_str()))
}

/// A plugin can't take the name of something you already use, like git or dir.
fn name_problem(name: &str) -> Option<String> {
    let letters = name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if !(2..=20).contains(&name.len()) || !letters || name.starts_with('-') {
        return Some(format!("\"{}\" can't be a command: use 2 to 20 small letters, numbers and -", clean(name, 20)));
    }
    (our_word(name) || shell_word(name) || installed(name)).then(|| format!("\"{name}\" is a command already, so a plugin can't use that name"))
}

/// Is this really a project, plugin or extension? And the checks only that kind needs.
pub(crate) fn check_kind(unpacked: &mut Unpacked, kind: Tab) -> Result<(), String> {
    let folder = inside(&unpacked.dir);
    match kind {
        Tab::Projects if is_project(&folder) => Ok(()),
        Tab::Projects => Err("it has no Rust or Python project in it".into()),
        Tab::Plugins => {
            // What it runs, read the way Velora will read it (JSON can write letters as \u0041).
            for (name, _, run) in read_plugin(&folder)? {
                crate::scan::check_text(&format!("the command {name}"), &run, &mut unpacked.report);
            }
            Ok(())
        }
        // An extension is one file with nothing but colours.
        _ => {
            let files = std::fs::read_dir(&folder).into_iter().flatten().count();
            let text = std::fs::read_to_string(folder.join(THEME_FILE)).unwrap_or_default();
            let slot = |name: &str| crate::mytheme::SLOTS.iter().any(|(slot, _, _)| *slot == name);
            let colour = |line: &str| line.split_once(' ').is_some_and(|(name, value)| slot(name) && crate::mytheme::parse_hex(value).is_some());
            if files == 1 && !text.is_empty() && text.lines().all(colour) { Ok(()) } else { Err("an extension has to be only a file of colours".into()) }
        }
    }
}

fn is_project(folder: &Path) -> bool {
    folder.join("Cargo.toml").exists() || crate::python::is_project(folder)
}

fn plugins_dir() -> PathBuf {
    data_dir().join("plugins")
}

/// Where a plugin or extension is kept once you have it. Projects can be downloaded again and again.
fn installed_at(entry: &Entry) -> Option<PathBuf> {
    match entry.kind {
        Tab::Plugins => Some(plugins_dir().join(slug(&entry.title))),
        Tab::Extensions => Some(crate::mytheme::extension_path(&theme_name(&entry.title))),
        _ => None,
    }
    .filter(|place| place.exists())
}

/// An extension's name for `theme NAME`. Velora's own theme names stay Velora's.
fn theme_name(title: &str) -> String {
    let name = slug(title);
    if crate::ui::THEMES.iter().any(|(theme, _)| *theme == name) { format!("{name}-theme") } else { name }
}

/// The extensions you have.
pub(crate) fn theme_names() -> Vec<String> {
    let files = std::fs::read_dir(data_dir().join("themes")).into_iter().flatten().flatten();
    files.filter_map(|file| file.file_name().to_string_lossy().strip_suffix(".txt").map(str::to_string)).collect()
}

/// Your plugins' commands for the Tab list, read once (and again when they change).
static COMMANDS: Mutex<Option<&'static [(&'static str, &'static str, &'static str)]>> = Mutex::new(None);

fn plugins() -> Vec<(PathBuf, Vec<PluginCommand>)> {
    let folders = std::fs::read_dir(plugins_dir()).into_iter().flatten().flatten().map(|entry| entry.path());
    folders.filter_map(|folder| read_plugin(&folder).ok().map(|commands| (folder, commands))).collect()
}

pub(crate) fn plugin_commands() -> &'static [(&'static str, &'static str, &'static str)] {
    if cfg!(test) {
        return &[]; // tests don't depend on what this computer has
    }
    let mut commands = COMMANDS.lock().unwrap_or_else(|e| e.into_inner());
    commands.get_or_insert_with(|| {
        // The command list wants words that stay forever. They are few, so they are simply kept.
        let keep = |text: String| -> &'static str { Box::leak(text.into_boxed_str()) };
        let all: Vec<_> = plugins().into_iter().flat_map(|(_, commands)| commands).map(|(name, about, _)| (keep(name), "", keep(about))).collect();
        Box::leak(all.into_boxed_slice())
    })
}

fn plugins_changed() {
    *COMMANDS.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// What a plugin's command runs, or None if no plugin has it.
pub(crate) fn plugin_command(name: &str, arg: &str) -> Option<String> {
    if cfg!(test) || !plugin_commands().iter().any(|(command, _, _)| *command == name) {
        return None;
    }
    // Read from the file each time, so a change you just made to your own plugin counts.
    let (folder, run) = plugins().into_iter().find_map(|(folder, commands)| commands.into_iter().find(|(command, _, _)| command == name).map(|(_, _, run)| (folder, run)))?;
    Some(format!("{} {arg}", run.replace("{folder}", &folder.display().to_string())).trim_end().to_string())
}

/// newplugin NAME: a small plugin that works right away, to change into your own.
pub(crate) fn new_plugin(name: &str) -> Result<Vec<String>, String> {
    if let Some(why) = name_problem(name) {
        return Err(why);
    }
    let folder = plugins_dir().join(name);
    if folder.exists() {
        return Err(format!("You already have a plugin called {name}."));
    }
    let example = json!({"commands": [{"name": name, "about": "Says hello", "run": format!("Write-Output 'Hello from {name}!'")}]});
    std::fs::create_dir_all(&folder)
        .and_then(|_| std::fs::write(folder.join(PLUGIN_FILE), format!("{example:#}\n")))
        .and_then(|_| std::env::set_current_dir(&folder))
        .map_err(|e| e.to_string())?;
    plugins_changed();
    Ok(vec![
        format!("Made the plugin {name}. Type {name} to try it; you're in its folder now."),
        format!("Change {PLUGIN_FILE}: \"run\" is what the command does. It can start your own files, like: {} \"{{folder}}{}{name}.py\"", if crate::os::WINDOWS { "python" } else { "python3" }, std::path::MAIN_SEPARATOR),
        "When it's good, type submit to share it.".into(),
    ])
}

/// Downloads one, checks its fingerprint and scans it.
fn download(entry: &Entry) -> Result<Unpacked, String> {
    let folder = data_dir().join("scan");
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let zip = folder.join(format!("download-{}.zip", std::process::id()));
    let get = || {
        let got = curl(&entry.url, "90").arg("-o").arg(&zip).status().map_err(|_| "curl is missing".to_string())?;
        if !got.success() {
            return Err("the download failed. Check your internet and try again".into());
        }
        if sha256(&zip).as_deref() != Some(&entry.sha256) {
            return Err("the file isn't the one that was approved, so it was thrown away".into());
        }
        let mut unpacked = unpack(&zip)?;
        check_kind(&mut unpacked, entry.kind)?;
        Ok(unpacked)
    };
    let result = get();
    let _ = std::fs::remove_file(&zip);
    result
}

/// Puts a scanned one where it belongs. Gives the lines to show in Velora afterwards.
fn install(entry: &Entry, unpacked: &Unpacked) -> Result<Vec<String>, String> {
    let from = inside(&unpacked.dir);
    let problem = |e: io::Error| e.to_string();
    let title = &entry.title;
    match entry.kind {
        Tab::Plugins => {
            let to = plugins_dir().join(slug(title));
            // A command another plugin already has would be ambiguous.
            let new = read_plugin(&from)?;
            for (folder, commands) in plugins() {
                if folder != to && let Some((name, _, _)) = commands.iter().find(|(name, _, _)| new.iter().any(|(other, _, _)| other == name)) {
                    return Err(format!("you already have a plugin with the command {name}"));
                }
            }
            std::fs::create_dir_all(plugins_dir()).map_err(problem)?;
            let _ = std::fs::remove_dir_all(&to); // an older version of the same plugin
            std::fs::rename(&from, &to).map_err(problem)?;
            plugins_changed();
            let names: Vec<String> = new.into_iter().map(|(name, _, _)| name).collect();
            Ok(vec![format!("Added the plugin {title}. Try it: type {}", names.join(" or "))])
        }
        Tab::Extensions => {
            let name = theme_name(title);
            std::fs::create_dir_all(data_dir().join("themes")).map_err(problem)?;
            std::fs::copy(from.join(THEME_FILE), crate::mytheme::extension_path(&name)).map_err(problem)?;
            crate::mytheme::forget_extension();
            Ok(vec![format!("Added the extension {title}. Try it: type theme {name}")])
        }
        _ => {
            let folder = home().join("velora-projects");
            std::fs::create_dir_all(&folder).map_err(problem)?;
            // Never over a folder you have already: that may have your own changes in it.
            let name = slug(title);
            let mut to = folder.join(&name);
            let mut number = 2;
            while to.exists() {
                to = folder.join(format!("{name}-{number}"));
                number += 1;
            }
            std::fs::rename(&from, &to).map_err(problem)?;
            std::env::set_current_dir(&to).map_err(problem)?;
            let mut lines = vec![format!("{title} is in {}. You're in its folder now: type run to try it.", to.display())];
            if to.join("requirements.txt").exists() {
                lines.push("It uses packages, so type install first.".into());
            }
            Ok(lines)
        }
    }
}

/// For a web address: "a b" -> "a%20b".
pub(crate) fn encode(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// The new-issue page on GitHub, with your title and description filled in.
fn issue_link(kind: Tab, title: &str, description: &str, zip: &str) -> String {
    let body = format!("**Kind:** {}\n**Description:** {description}\n\n**File:** (drag {zip} from your Desktop onto this line, then press Create)\n", kind.one());
    format!("{REPO}/issues/new?title={}&body={}", encode(&format!("[community] {title}")), encode(&body))
}

/// The Submit page's boxes.
struct Form {
    kind: Tab,
    title: String,
    description: String,
    focus: usize, // 0 kind, 1 title, 2 description, 3 the button
}

/// What you are about to send in: the folder you're in. Err says what to do first.
fn source(kind: Tab) -> Result<PathBuf, String> {
    let folder = std::env::current_dir().map_err(|e| e.to_string())?;
    match kind {
        Tab::Projects if is_project(&folder) => Ok(folder),
        Tab::Projects => Err("Go into your project first (cd NAME), then type submit.".into()),
        Tab::Plugins if folder.join(PLUGIN_FILE).exists() => Ok(folder),
        Tab::Plugins => Err("Go into your plugin's folder first, or make one with newplugin NAME.".into()),
        _ => Ok(PathBuf::new()), // your own colours (theme mine)
    }
}

impl Form {
    fn problem(&self) -> Option<String> {
        if let Err(why) = source(self.kind) {
            return Some(why);
        }
        if clean(&self.title, 50).chars().count() < 3 {
            return Some("Give it a title of at least 3 letters.".into());
        }
        (clean(&self.description, LONGEST).chars().count() < 10).then(|| "Write a few words about what it does.".into())
    }

    /// Zips it onto the Desktop and scans it. Gives the zip and the GitHub page to open.
    fn pack(&self, desktop: &Path) -> Result<(PathBuf, Unpacked, String), String> {
        let (title, description) = (clean(&self.title, 50), clean(&self.description, LONGEST));
        let folder = source(self.kind)?;
        let name = format!("{}.zip", slug(&title));
        let zip = desktop.join(&name);
        if zip.exists() {
            return Err(format!("There's already a {name} on your Desktop. Move it, or pick another title."));
        }
        let link = issue_link(self.kind, &title, &description, &name);
        if link.len() > 2000 {
            return Err("The description is too long. Make it shorter.".into());
        }
        if self.kind == Tab::Extensions {
            let theme = data_dir().join("scan").join(slug(&title));
            let made = std::fs::create_dir_all(&theme).and_then(|_| std::fs::write(theme.join(THEME_FILE), crate::mytheme::text(crate::mytheme::colours())));
            let zipped = made.map_err(|e| e.to_string()).and_then(|_| zip_folder(&theme, &zip));
            let _ = std::fs::remove_dir_all(&theme);
            zipped?;
        } else {
            zip_folder(&folder, &zip)?;
        }
        // The same scan everyone else will run. It also stops you from sending your own keys.
        let problem = match unpack(&zip).and_then(|mut unpacked| check_kind(&mut unpacked, self.kind).map(|_| unpacked)) {
            Ok(unpacked) if unpacked.report.level() != Level::Blocked => return Ok((zip, unpacked, link)),
            Ok(unpacked) => {
                let blocked = unpacked.report.found.iter().filter(|(level, _)| *level == Level::Blocked);
                format!("The scan blocked it. {}", blocked.take(5).map(|(_, line)| line.as_str()).collect::<Vec<_>>().join(" · "))
            }
            Err(why) => format!("This can't be sent in: {why}."),
        };
        let _ = std::fs::remove_file(&zip); // the zip this made a moment ago
        Err(problem)
    }

    /// Packs it and opens the GitHub page. Gives what to do next.
    fn send(&self) -> Result<Vec<String>, String> {
        let (zip, unpacked, link) = self.pack(&desktop())?;
        let name = zip.file_name().unwrap_or_default().to_string_lossy().to_string();
        crate::os::open_link(&link).map_err(|e| e.to_string())?;
        Ok(vec![
            format!("{} ({name} is on your Desktop.)", unpacked.report.title()),
            String::new(),
            "Your browser opened a page on GitHub. Two things left:".into(),
            format!("  1. Drag {name} from your Desktop into the text there"),
            "  2. Press Create".into(),
            String::new(),
            "It's public: anyone can see what you send. It needs a free GitHub account.".into(),
            "Crumbs looks at it, and once it's approved everyone can download it here.".into(),
        ])
    }
}

/// What the page shows now.
enum View {
    List,
    /// One of them, and its scan once it was downloaded (or what went wrong).
    Detail(Entry, Option<Result<Unpacked, String>>),
    Sent(Result<Vec<String>, String>),
}

struct Page {
    tab: Tab,
    selected: usize,
    entries: Result<Vec<Entry>, String>,
    view: View,
    form: Form,
    busy: &'static str,         // what it's doing, while you wait
    logo_columns: u16,          // how wide the logo at the top is
    clicks: Vec<(Rect, usize)>, // what is where: 0-3 a tab, ROW and up a row or a box
}

const ROW: usize = 10;

impl Page {
    fn new(tab: Tab, logo_columns: u16) -> Page {
        let kind = [Tab::Plugins, Tab::Projects].into_iter().find(|kind| source(*kind).is_ok()).unwrap_or(Tab::Projects);
        let form = Form { kind, title: String::new(), description: String::new(), focus: 1 };
        Page { tab, selected: 0, entries: Ok(Vec::new()), view: View::List, form, busy: "", logo_columns, clicks: Vec::new() }
    }

    fn shown(&self) -> Vec<&Entry> {
        self.entries.iter().flatten().filter(|entry| entry.kind == self.tab).collect()
    }

    fn open_tab(&mut self, tab: Tab) {
        (self.tab, self.selected, self.view) = (tab, 0, View::List);
    }

    fn draw(&mut self, frame: &mut Frame) {
        let area = frame.area();
        let mut clicks = Vec::new();
        let beside = Rect { x: 2 + self.logo_columns, y: 0, width: area.width.saturating_sub(4 + self.logo_columns), height: 2 }.intersection(area);
        frame.render_widget(Paragraph::new(vec![Line::from("Velora community").fg(TEXT).bold(), Line::from("made by people like you").fg(DIM)]), beside);
        let mut put = |lines: Vec<Line<'static>>, y: u16, height: u16| {
            let place = Rect { x: 2, y, width: area.width.saturating_sub(4), height }.intersection(area);
            frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), place);
        };
        // The tabs, each one clickable.
        let (mut spans, mut x) = (Vec::new(), 2);
        for (i, tab) in TABS.into_iter().enumerate() {
            let text = format!(" {} ", tab.title());
            let width = text.len() as u16;
            clicks.push((Rect { x, y: 3, width, height: 1 }, i));
            x += width + 2;
            spans.push(if tab == self.tab { Span::from(text).fg(BLUE).bold().underlined() } else { Span::from(text).fg(DIM) });
            spans.push(Span::from("  "));
        }
        put(vec![Line::from(spans)], 3, 1);

        let room = area.height.saturating_sub(7);
        let hint = match &self.view {
            View::Sent(result) => {
                let lines = match result {
                    Ok(lines) => lines.iter().map(|line| Line::from(line.clone()).fg(TEXT)).collect(),
                    Err(why) => vec![Line::from(format!("x {why}")).fg(ERROR)],
                };
                put(lines, 5, room);
                "Enter or Esc back"
            }
            View::Detail(entry, scan) => {
                let (lines, hint) = detail(entry, scan.as_ref());
                put(lines, 5, room);
                hint
            }
            View::List if self.tab == Tab::Submit => {
                let form = &self.form;
                let line = |i: usize, name: &str, text: &str| {
                    let on = form.focus == i;
                    Line::from(vec![
                        Span::from(if on { "› " } else { "  " }).fg(BLUE).bold(),
                        Span::from(format!("{name:<13}")).fg(if on { BLUE } else { DIM }),
                        Span::from(text.to_string()).fg(TEXT),
                        Span::from(if on && (i == 1 || i == 2) { "█" } else { "" }).fg(DIM),
                    ])
                };
                let what = match source(form.kind) {
                    Ok(folder) if folder.as_os_str().is_empty() => Line::from("  Sends your own colours (theme mine; change them with color)").fg(DIM),
                    Ok(folder) => Line::from(format!("  Language: {}. Sends this folder: {}", language(&folder, form.kind), folder.display().to_string().replacen(&home().display().to_string(), "~", 1))).fg(DIM),
                    Err(why) => Line::from(format!("  {why}")).fg(ERROR),
                };
                put(vec![Line::from("Share something you made. It's scanned first, then you send it in on GitHub.").fg(TEXT)], 5, 1);
                put(vec![line(0, "Kind", &format!("‹ {} ›", form.kind.one())), what], 7, 2);
                put(vec![line(1, "Title", &form.title)], 10, 1);
                put(vec![line(2, "Description", &form.description)], 12, 5);
                let button = if form.focus == 3 { Line::from("› Scan and send in").fg(BLUE).bold() } else { Line::from("  Scan and send in").fg(TEXT) };
                let why = form.problem().filter(|_| form.focus == 3).unwrap_or_default();
                put(vec![button, Line::from(format!("  {why}")).fg(ERROR)], 18, 2);
                for (i, y, height) in [(0, 7, 1), (1, 10, 1), (2, 12, 5), (3, 18, 1)] {
                    clicks.push((Rect { x: 2, y, width: area.width.saturating_sub(4), height }, ROW + i));
                }
                "↑↓ next box   ←→ change the kind   Enter next   Esc close"
            }
            View::List => {
                let entries = self.shown();
                let fits = (room / 3).max(1) as usize; // each one takes two lines and a gap
                let first = (self.selected + 1).saturating_sub(fits);
                let mut lines = Vec::new();
                for (i, entry) in entries.iter().enumerate().skip(first).take(fits) {
                    let on = i == self.selected;
                    clicks.push((Rect { x: 0, y: 5 + lines.len() as u16, width: area.width, height: 2 }, ROW + i));
                    lines.push(Line::from(vec![
                        Span::from(if on { "› " } else { "  " }).fg(BLUE).bold(),
                        Span::from(entry.title.clone()).fg(if on { BLUE } else { TEXT }).bold(),
                        Span::from(format!("  by {}", entry.author)).fg(DIM),
                        Span::from(if entry.language.is_empty() { String::new() } else { format!("  · {}", entry.language) }).fg(BLUE),
                        Span::from(if installed_at(entry).is_some() { "  ✓ you have it" } else { "" }).fg(ACCENT),
                    ]));
                    let width = area.width.saturating_sub(8) as usize;
                    let more = if entry.description.chars().count() > width { "…" } else { "" };
                    lines.push(Line::from(format!("  {}{more}", entry.description.chars().take(width).collect::<String>())).fg(DIM));
                    lines.push(Line::from(""));
                }
                if self.busy.is_empty() && entries.is_empty() {
                    lines = match &self.entries {
                        Err(why) => vec![Line::from(format!("x {why}")).fg(ERROR)],
                        Ok(_) => vec![
                            Line::from(format!("No {} yet. Be the first!", self.tab.title().to_lowercase())).fg(TEXT),
                            Line::from("Go to Submit yours (→) to send one in.").fg(DIM),
                        ],
                    };
                }
                put(lines, 5, room);
                "←→ page   ↑↓ pick   Enter open   Esc close"
            }
        };
        let last = if self.busy.is_empty() { Line::from(hint).fg(DIM) } else { Line::from(self.busy).fg(ACCENT).bold() };
        put(vec![last], area.height.saturating_sub(1), 1);
        self.clicks = clicks;
    }
}

/// The page of one project, plugin or extension, and which keys work on it.
fn detail(entry: &Entry, scan: Option<&Result<Unpacked, String>>) -> (Vec<Line<'static>>, &'static str) {
    let mut lines = vec![
        Line::from(vec![Span::from(entry.title.clone()).fg(BLUE).bold(), Span::from(format!("  {} by {}", entry.kind.one(), entry.author)).fg(DIM)]),
        Line::from(""),
        Line::from(entry.description.clone()).fg(TEXT),
        Line::from(""),
    ];
    let how = match entry.language {
        "Rust" => "Velora goes to rust mode when you take it",
        "Python" => "Velora goes to python mode when you take it",
        _ => "it works in every mode",
    };
    if !entry.language.is_empty() {
        lines.extend([Line::from(vec![Span::from(format!("Language: {}", entry.language)).fg(BLUE).bold(), Span::from(format!("  ({how})")).fg(DIM)]), Line::from("")]);
    }
    let unpacked = match scan {
        None => {
            lines.push(Line::from("Velora downloads it and scans it first. Nothing in it runs until you say so.").fg(DIM));
            let have = installed_at(entry).is_some();
            return (lines, if have { "Enter download again   R remove it   Esc back" } else { "Enter download and scan   Esc back" });
        }
        Some(Err(why)) => {
            lines.push(Line::from(format!("x {why}.")).fg(ERROR));
            return (lines, "Esc back");
        }
        Some(Ok(unpacked)) => unpacked,
    };
    let report = &unpacked.report;
    let blocked = report.level() == Level::Blocked;
    lines.push(Line::from(report.title()).fg(if blocked { ERROR } else { ACCENT }).bold());
    lines.extend(report.found.iter().take(12).map(|(level, line)| Line::from(format!("  • {line}")).fg(if *level == Level::Blocked { ERROR } else { TEXT })));
    if report.found.len() > 12 {
        lines.push(Line::from(format!("  and {} more", report.found.len() - 12)).fg(DIM));
    }
    if report.defender {
        lines.push(Line::from("  ✓ Windows Defender found nothing").fg(TEXT));
    }
    lines.push(Line::from(""));
    if blocked {
        lines.push(Line::from("It was thrown away. You can't use it.").fg(TEXT));
        return (lines, "Esc back");
    }
    lines.push(Line::from("A scan can miss things: only use code from people you trust.").fg(DIM));
    (lines, if entry.kind == Tab::Projects { "Enter put it in your projects   Esc throw it away" } else { "Enter add it   Esc throw it away" })
}

impl App {
    /// The community pages, over the whole window, until you close them or took something from them.
    pub(crate) fn open_community(&mut self, terminal: &mut DefaultTerminal, tab: Tab) -> io::Result<()> {
        if self.busy() || self.ai_busy() {
            return Ok(());
        }
        terminal.clear()?; // the logo is a picture, which only a clear takes away
        let result = self.community_pages(terminal, &mut Page::new(tab, self.logo_columns));
        self.logo_dirty = true;
        terminal.clear()?;
        result?.iter().for_each(|line| self.say(line, ACCENT));
        Ok(())
    }

    fn community_pages(&mut self, terminal: &mut DefaultTerminal, page: &mut Page) -> io::Result<Vec<String>> {
        let mut theme = self.theme.clone();
        let (size, columns) = (self.logo_pixels, self.logo_columns);
        let mut drawn = None; // the theme and window size the logo was drawn for
        let mut draw = |page: &mut Page, theme: &str| {
            terminal.hide_cursor()?;
            terminal.draw(|frame| {
                page.draw(frame);
                crate::ui::paint(theme, frame);
            })?;
            let now = Some((theme.to_string(), terminal.size()?));
            if drawn != now {
                let logo = crate::logo::picture(&crate::logo::community_pixels(theme, size), size, columns - 1);
                let mut out = io::stdout();
                execute!(out, MoveTo(2, 0))?;
                out.write_all(logo.as_bytes())?;
                out.flush()?;
                drawn = now;
            }
            io::Result::Ok(())
        };
        page.busy = "Getting the list…";
        draw(page, &theme)?;
        page.entries = get_list();
        page.busy = "";
        loop {
            draw(page, &theme)?;
            let mut key = match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press => {
                    // (AltGr counts as Ctrl+Alt, and it types letters like @.)
                    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL) && !key.modifiers.contains(KeyModifiers::ALT);
                    match key.code {
                        KeyCode::Char('c') if ctrl => KeyCode::Esc,
                        KeyCode::Char(_) if ctrl => continue,
                        code => code,
                    }
                }
                Event::Mouse(mouse) => match mouse.kind {
                    MouseEventKind::ScrollUp => KeyCode::Up,
                    MouseEventKind::ScrollDown => KeyCode::Down,
                    MouseEventKind::Down(_) => match page.clicks.iter().find(|(place, _)| place.contains((mouse.column, mouse.row).into())).map(|(_, what)| *what) {
                        Some(tab) if tab < ROW => {
                            page.open_tab(TABS[tab]);
                            continue;
                        }
                        Some(row) if page.tab == Tab::Submit => {
                            page.form.focus = row - ROW;
                            match row - ROW {
                                0 => KeyCode::Right, // the next kind
                                3 => KeyCode::Enter,
                                _ => continue,
                            }
                        }
                        Some(row) => {
                            page.selected = row - ROW;
                            KeyCode::Enter
                        }
                        None => continue,
                    },
                    _ => continue,
                },
                _ => continue,
            };
            if key == KeyCode::Tab {
                key = if page.tab == Tab::Submit { KeyCode::Down } else { KeyCode::Right };
            }
            match &mut page.view {
                View::Sent(result) => {
                    if matches!(key, KeyCode::Enter | KeyCode::Esc) {
                        // Sent: the boxes are empty again. Something was wrong: they still have your text.
                        if result.is_ok() {
                            (page.form.title, page.form.description, page.form.focus) = (String::new(), String::new(), 1);
                        }
                        page.view = View::List;
                    }
                }
                View::Detail(entry, scan) => match (key, &scan) {
                    (KeyCode::Esc | KeyCode::Left, _) => page.view = View::List,
                    (KeyCode::Char('r' | 'R'), None) => {
                        if let Some(place) = installed_at(entry) {
                            let removed = if place.is_dir() { std::fs::remove_dir_all(&place) } else { std::fs::remove_file(&place) };
                            plugins_changed();
                            crate::mytheme::forget_extension();
                            if let Err(e) = removed {
                                *scan = Some(Err(format!("it couldn't be removed: {e}")));
                                continue;
                            }
                            if entry.kind == Tab::Extensions && self.theme == theme_name(&entry.title) {
                                self.use_theme("default"); // it was the look you had on
                                theme = self.theme.clone();
                            }
                        }
                        page.view = View::List;
                    }
                    (KeyCode::Enter, None) => {
                        let entry = entry.clone();
                        page.busy = "Downloading and scanning… (this can take a few seconds)";
                        draw(page, &theme)?;
                        let result = download(&entry);
                        page.busy = "";
                        if let Ok(unpacked) = &result
                            && unpacked.report.level() == Level::Blocked
                        {
                            let _ = std::fs::remove_dir_all(&unpacked.dir); // gone right away
                        }
                        page.view = View::Detail(entry, Some(result));
                    }
                    (KeyCode::Enter, Some(Ok(unpacked))) if unpacked.report.level() != Level::Blocked => match install(entry, unpacked) {
                        Ok(lines) => {
                            if entry.kind == Tab::Projects {
                                self.set_mode(if Path::new("Cargo.toml").exists() { crate::Mode::Rust } else { crate::Mode::Python });
                            }
                            return Ok(lines);
                        }
                        Err(why) => *scan = Some(Err(why)),
                    },
                    _ => {}
                },
                View::List if page.tab == Tab::Submit => {
                    let form = &mut page.form;
                    match (key, form.focus) {
                        (KeyCode::Esc, _) => return Ok(Vec::new()),
                        (KeyCode::Up | KeyCode::BackTab, 0) => page.open_tab(Tab::Extensions),
                        (KeyCode::Up | KeyCode::BackTab, _) => form.focus -= 1,
                        (KeyCode::Left, 0) => form.kind = TABS[(form.kind as usize + 2) % 3],
                        (KeyCode::Right, 0) => form.kind = TABS[(form.kind as usize + 1) % 3],
                        (KeyCode::Enter, 3) => {
                            if form.problem().is_none() {
                                page.busy = "Zipping and scanning… (this can take a few seconds)";
                                draw(page, &theme)?;
                                page.view = View::Sent(page.form.send());
                                page.busy = "";
                            }
                        }
                        (KeyCode::Down | KeyCode::Enter, _) => form.focus = (form.focus + 1).min(3),
                        (KeyCode::Backspace, 1) => _ = form.title.pop(),
                        (KeyCode::Backspace, 2) => _ = form.description.pop(),
                        (KeyCode::Char(c), 1) if form.title.chars().count() < 50 => form.title.push(c),
                        (KeyCode::Char(c), 2) if form.description.chars().count() < LONGEST => form.description.push(c),
                        _ => {}
                    }
                }
                View::List => {
                    let count = page.shown().len();
                    let at = page.tab as usize;
                    match key {
                        KeyCode::Esc => return Ok(Vec::new()),
                        KeyCode::Right => page.open_tab(TABS[(at + 1) % 4]),
                        KeyCode::Left | KeyCode::BackTab => page.open_tab(TABS[(at + 3) % 4]),
                        KeyCode::Up => page.selected = page.selected.saturating_sub(1),
                        KeyCode::Down => page.selected = (page.selected + 1).min(count.saturating_sub(1)),
                        KeyCode::Enter => {
                            if let Some(entry) = page.shown().get(page.selected).map(|entry| (*entry).clone()) {
                                page.view = View::Detail(entry, None);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }
}

/// Example pages for the pictures in ui.rs.
#[cfg(test)]
pub(crate) fn example_pages(mut save: impl FnMut(&str, &mut dyn FnMut(&mut Frame))) {
    let entry = |title: &str, about: &str| Entry { kind: Tab::Projects, title: title.into(), description: about.into(), author: "example-user".into(), url: String::new(), sha256: String::new(), language: "Python" };
    let weather = entry("Weather in the terminal", "Shows today's weather for your city with little drawings.");
    let scanned = |file: &str, text: &str| {
        let mut report = crate::scan::Report { defender: true, ..Default::default() };
        crate::scan::check_text(file, text, &mut report);
        View::Detail(weather.clone(), Some(Ok(Unpacked { dir: PathBuf::from("no-such-folder"), report })))
    };
    for (name, tab, view) in [
        ("20-community", Tab::Projects, View::List),
        ("21-community-empty", Tab::Plugins, View::List),
        ("22-community-careful", Tab::Projects, scanned("weather/main.py", "import requests")),
        ("23-community-blocked", Tab::Projects, scanned("weather/main.py", "exec(base64) https://discord.com/api/webhooks/")),
        ("24-community-submit", Tab::Submit, View::List),
    ] {
        let mut page = Page::new(tab, 7);
        page.entries = Ok(vec![Entry { language: "Rust", ..entry("Guess the number", "A small game: the computer picks a number and you guess it. Good first project.") }, weather.clone()]);
        page.view = view;
        page.form = Form { kind: Tab::Extensions, title: "Deep purple".into(), description: "A calm dark theme with purple commands and a gold logo.".into(), focus: 2 };
        save(name, &mut |frame| page.draw(frame));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_only_good_entries() {
        let sha = "a".repeat(64);
        let one = |kind: &str, url: &str| json!({"kind": kind, "title": "My\u{1b}[31m game\n", "description": "Fun", "author": "me", "url": url, "sha256": sha});
        let good = "https://github.com/user-attachments/files/123/game.zip";
        let list = json!([one("project", good), one("virus", good), one("plugin", "https://example.com/x.zip"), one("plugin", &format!("{good}/../x"))]).to_string();
        let entries = read_list(&list).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!((entries[0].kind, entries[0].title.as_str()), (Tab::Projects, "My[31m game")); // no colour codes
        assert_eq!(read_list("oops"), None);
        let mut known = one("project", good);
        assert_eq!(entries[0].language, ""); // an older list doesn't say
        known["language"] = json!("Python");
        assert_eq!(read_list(&json!([known]).to_string()).unwrap()[0].language, "Python");
        known["language"] = json!("Klingon");
        assert_eq!(read_list(&json!([known]).to_string()).unwrap()[0].language, "");
    }

    #[test]
    fn makes_names_and_links() {
        assert_eq!(slug("My Cool Game!"), "my-cool-game");
        assert_eq!(slug("../../x"), "x");
        assert_eq!(slug("日本"), "untitled");
        assert_eq!(theme_name("Ocean"), "ocean-theme");
        let link = issue_link(Tab::Plugins, "A & B", "x#y", "a-b.zip");
        assert!(link.contains("title=%5Bcommunity%5D%20A%20%26%20B&body=") && link.contains("x%23y"));
    }

    #[test]
    fn plugins_cant_take_other_names() {
        assert_eq!(name_problem("dice-roll"), None);
        for bad in ["git", "run", "ls", "python", "cargo", "Dice", "a", "x;y", "-x", if crate::os::WINDOWS { "notepad" } else { "tar" }] {
            assert!(name_problem(bad).is_some(), "{bad}");
        }
    }

    #[test]
    fn checks_what_kind_it_is() {
        let dir = std::env::temp_dir().join(format!("velora-kind-{}", std::process::id()));
        let folder = dir.join("thing");
        std::fs::create_dir_all(&folder).unwrap();
        let mut unpacked = Unpacked { dir, report: Default::default() };
        assert!(check_kind(&mut unpacked, Tab::Projects).is_err());
        std::fs::write(folder.join(THEME_FILE), "accent #ff8800\nlogo #000\n").unwrap();
        assert!(check_kind(&mut unpacked, Tab::Extensions).is_ok());
        std::fs::write(folder.join(THEME_FILE), "accent #ff8800\nstart calc\n").unwrap();
        assert!(check_kind(&mut unpacked, Tab::Extensions).is_err());
        assert_eq!((language(&unpacked.dir, Tab::Extensions), language(&unpacked.dir, Tab::Projects)), ("any language", "Python"));
        std::fs::write(folder.join("Cargo.toml"), "").unwrap();
        assert_eq!(language(&unpacked.dir, Tab::Projects), "Rust");
        // A command that hides its danger behind JSON's \u letters is still found.
        std::fs::write(folder.join(PLUGIN_FILE), r#"{"commands": [{"name": "dice-roll", "about": "Rolls", "run": "\u0069ex(1)"}]}"#).unwrap();
        assert!(check_kind(&mut unpacked, Tab::Plugins).is_ok());
        assert_eq!(unpacked.report.level(), Level::Blocked);
    }

    #[test]
    fn packs_your_colours_to_send_in() {
        let desktop = std::env::temp_dir().join(format!("velora-pack-{}", std::process::id()));
        std::fs::create_dir_all(&desktop).unwrap();
        let form = Form { kind: Tab::Extensions, title: "Test look".into(), description: "Only for a test, really.".into(), focus: 3 };
        assert_eq!(form.problem(), None);
        let (zip, unpacked, _) = form.pack(&desktop).unwrap();
        assert!(zip.ends_with("test-look.zip") && unpacked.report.level() == Level::Safe);
        assert!(form.pack(&desktop).is_err()); // never over a file that is there already
        std::fs::remove_dir_all(desktop).unwrap();
    }
}
