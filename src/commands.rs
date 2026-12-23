// What Velora Terminal's commands do: parsing what you type, running it,
// Claude mode, and the /rust hook.

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use ratatui::DefaultTerminal;
use ratatui::style::Color;

use crate::{App, Mode};
use crate::ask::{Ai, Pick, any_ai};
use crate::community::Tab;
pub(crate) use crate::os::home;
use crate::os::WINDOWS;
use crate::ui::{ACCENT, BLUE, Click, ERROR, TEXT};

/// Commands that just run a program: (what you type, what it runs, usage line if it needs an argument).
/// Anything typed after the command goes on the end, so `run -- 5` runs `cargo run -- 5`.
const PROGRAMS: [(&str, &str, Option<&str>); 21] = [
    ("new", "cargo new", Some("new NAME   e.g. new hello")),
    ("run", "cargo run", None),
    ("build", "cargo build", None),
    ("release", "cargo build --release", None),
    ("check", "cargo check", None),
    ("test", "cargo test", None),
    ("bench", "cargo bench", None),
    ("fmt", "cargo fmt", None),
    ("clippy", "cargo clippy", None),
    ("clean", "cargo clean", None),
    ("doc", "cargo doc --open", None),
    ("add", "cargo add", Some("add CRATE   e.g. add rand")),
    ("remove", "cargo remove", Some("remove CRATE   e.g. remove rand")),
    ("tree", "cargo tree", None),
    ("search", "cargo search", Some("search WORDS   e.g. search json")),
    ("install", "cargo install", Some("install CRATE   e.g. install ripgrep")),
    ("explain", "rustc --explain", Some("explain CODE   e.g. explain E0382")),
    ("version", "rustc --version; cargo --version; rustup --version", None),
    ("rustup", "rustup update", None),
    ("git", "git", Some("git WORDS   e.g. git status")),
    ("pwd", if WINDOWS { "(Get-Location).Path" } else { "pwd" }, None),
];

/// Every Velora command for the suggestion list: (name, what to type after it, what it does).
/// Words in CAPITALS are what you fill in, e.g. new NAME means type new hello.
pub(crate) const COMMANDS: &[(&str, &str, &str)] = &[
    ("help", "", "Show all the commands"),
    ("clear", "", "Clear the screen"),
    ("exit", "", "Close Velora Terminal"),
    ("quit", "", "Close Velora Terminal"),
    ("claude", "", "Open Claude Code here (type rust there to come back)"),
    ("remote", "on/off", "Use Claude from your phone or claude.ai (Velora stays open)"),
    ("claudemode", "", "Same as claude"),
    ("codex", "", "Open Codex here (type /quit there to come back)"),
    ("rust", "", "Come back to rust mode"),
    ("python", "", "Go to python mode: the same commands, for Python projects"),
    ("javascript", "", "Go to javascript mode, for JavaScript projects"),
    ("java", "", "Go to java mode, for Java projects"),
    ("c#", "", "Go to c# mode, for C# projects"),
    ("c++", "", "Go to c++ mode, for C++ projects"),
    ("cd", "FOLDER", "Go into a folder (cd .. goes back up)"),
    ("new", "NAME", "Make a new project"),
    ("run", "", "Build your project and start it"),
    ("build", "", "Build your project"),
    ("release", "", "Build a fast, final version"),
    ("check", "", "Look for mistakes without building"),
    ("test", "", "Run your tests"),
    ("bench", "", "Time how fast your code is"),
    ("fmt", "", "Make your code neat"),
    ("clippy", "", "Get tips to make your code better"),
    ("clean", "", "Delete the build files"),
    ("doc", "", "Make the docs and open them"),
    ("add", "CRATE", "Add a crate (a library) to your project"),
    ("remove", "CRATE", "Take a crate out of your project"),
    ("tree", "", "Show which crates use which"),
    ("search", "WORDS", "Find crates on crates.io"),
    ("install", "CRATE", "Install a program made in Rust"),
    ("explain", "CODE", "Explain an error code, e.g. explain E0382"),
    ("version", "", "Show your Rust version"),
    ("rustup", "", "Update Rust"),
    ("git", "WORDS", "Run git, e.g. git status"),
    ("pwd", "", "Show which folder you are in"),
    ("askclaude", "QUESTION", "Ask Claude; it sees your screen, files and notes"),
    ("askcodex", "QUESTION", "Ask Codex (ChatGPT); it sees your screen, files and notes"),
    ("ask", "QUESTION", "Ask Claude, ChatGPT, or both at once as a team"),
    ("model", "", "Pick which model ask uses"),
    ("effort", "", "Pick how hard it thinks"),
    ("usage", "", "Show how much of your limits you used"),
    ("theme", "NAME", "Change the colours (type theme to see them all)"),
    ("color", "NAME #HEX", "Pick your own colours, the logo too (theme mine)"),
    ("logo", "PICTURE", "Use any picture as the logo (logo reset for the normal one)"),
    ("share", "", "Zip your project to send to a friend (without target)"),
    ("community", "", "Projects, plugins and extensions from other people"),
    ("projects", "", "Projects other people made: download one and try it"),
    ("plugins", "", "Plugins: new commands for Velora"),
    ("extensions", "", "Extensions: new looks for Velora"),
    ("submit", "", "Send in your own project, plugin or extension"),
    ("newplugin", "NAME", "Make a new plugin to start from"),
    ("scan", "ZIP", "Check a zip for dangerous code before you use it"),
    ("github", "", "Open Velora's open-source code on GitHub"),
    ("changelog", "", "What is new in each version"),
    ("credits", "", "Who made Velora Terminal"),
    ("update", "", "Get the newest version of Velora"),
    ("downgrade", "", "Go back to an older version of Velora"),
    ("downloads", "", "Get Velora for another computer: Windows, Linux or macOS"),
    ("guide", "", "Show the first-time guide again"),
    ("undo", "", "Take back what Claude or Codex changed in your files"),
    ("redo", "", "Make that change again after undo"),
    ("why", "", "Explains your last error simply, without fixing it for you"),
    ("agents", "TASK", "A few agents work on it together; click one to see its work"),
    ("newchat", "", "Start a new chat (it forgets the old one)"),
    ("ultracode", "on/off", "Turn Ultracode on or off"),
    ("fastmode", "on/off", "Turn fast mode on or off"),
    ("notes", "", "Open NOTES.md to plan your project"),
    ("note", "TEXT", "Add a line to NOTES.md"),
    // The real Rust tools, typed in full. These are not Velora shortcuts: they run as normal shell commands.
    ("cargo", "", "Rust's build tool (shows its help)"),
    ("cargo new", "NAME", "Make a new project in a new folder"),
    ("cargo init", "", "Make a project in this folder"),
    ("cargo build", "", "Build your project"),
    ("cargo build --release", "", "Build a fast, final version"),
    ("cargo run", "", "Build your project and start it"),
    ("cargo check", "", "Look for mistakes without building"),
    ("cargo test", "", "Run your tests"),
    ("cargo bench", "", "Time how fast your code is"),
    ("cargo doc", "", "Make the docs (add --open to see them)"),
    ("cargo clean", "", "Delete the build files"),
    ("cargo add", "CRATE", "Add a crate to your project"),
    ("cargo remove", "CRATE", "Take a crate out of your project"),
    ("cargo update", "", "Get newer versions of your crates"),
    ("cargo search", "WORDS", "Find crates on crates.io"),
    ("cargo install", "CRATE", "Install a program made in Rust"),
    ("cargo uninstall", "CRATE", "Remove a program you installed"),
    ("cargo fmt", "", "Make your code neat"),
    ("cargo clippy", "", "Get tips to make your code better"),
    ("cargo fix", "", "Let cargo fix warnings for you"),
    ("cargo tree", "", "Show which crates use which"),
    ("cargo publish", "", "Share your crate on crates.io"),
    ("cargo package", "", "Pack your crate into one file"),
    ("cargo login", "", "Sign in to crates.io"),
    ("cargo logout", "", "Sign out of crates.io"),
    ("cargo owner", "", "Choose who can publish your crate"),
    ("cargo yank", "", "Hide a published version from new projects"),
    ("cargo vendor", "", "Copy all crates' code into your project"),
    ("cargo fetch", "", "Download the crates without building"),
    ("cargo generate-lockfile", "", "Make a new Cargo.lock"),
    ("cargo metadata", "", "Print project info (for other tools)"),
    ("cargo locate-project", "", "Show where Cargo.toml is"),
    ("cargo pkgid", "", "Show your project's full name"),
    ("cargo rustc", "", "Build with extra compiler settings"),
    ("cargo rustdoc", "", "Make docs with extra settings"),
    ("cargo report", "", "Show notes about the last build"),
    ("cargo info", "CRATE", "Show details about a crate"),
    ("cargo config", "", "Show cargo's settings (nightly only)"),
    ("cargo help", "", "Get help for cargo"),
    ("cargo version", "", "Show cargo's version"),
    ("cargo -V", "", "Show cargo's version"),
    ("cargo --version", "", "Show cargo's version"),
    ("rustc", "FILE", "Turn one .rs file into a program"),
    ("rustc --version", "", "Show the compiler's version"),
    ("rustc --explain", "CODE", "Explain an error code"),
    ("rustc -O", "FILE", "Make a fast program from one file"),
    ("rustc --edition", "2024 FILE", "Use a chosen Rust edition"),
    ("rustc --emit", "asm FILE", "Show the machine code"),
    ("rustc -o", "NAME FILE", "Choose the program's name"),
    ("rustc --test", "FILE", "Build the file's tests"),
    ("rustc --crate-type", "lib FILE", "Make a library, not a program"),
    ("rustup update", "", "Update Rust to the newest version"),
    ("rustup show", "", "Show which Rust you are using"),
    ("rustup default", "TOOLCHAIN", "Pick which Rust to use, e.g. stable"),
    ("rustup toolchain list", "", "List the Rusts you have"),
    ("rustup toolchain install", "TOOLCHAIN", "Install a Rust, e.g. nightly"),
    ("rustup toolchain uninstall", "TOOLCHAIN", "Remove a Rust"),
    ("rustup target list", "", "List systems you can build for"),
    ("rustup target add", "TARGET", "Add a system to build for"),
    ("rustup target remove", "TARGET", "Remove a system"),
    ("rustup component list", "", "List extra tools (clippy, rustfmt...)"),
    ("rustup component add", "NAME", "Add an extra tool"),
    ("rustup component remove", "NAME", "Remove an extra tool"),
    ("rustup doc", "", "Open Rust's docs (no internet needed)"),
    ("rustup doc --book", "", "Open the Rust book"),
    ("rustup doc --std", "", "Open the standard library docs"),
    ("rustup self update", "", "Update rustup itself"),
    ("rustup override set", "TOOLCHAIN", "Use a Rust in this folder only"),
    ("rustup override unset", "", "Stop using this folder's own Rust"),
    ("rustup run", "TOOLCHAIN COMMAND", "Run a command with a chosen Rust"),
    ("rustup which", "TOOL", "Show where a tool is, e.g. rustc"),
    ("rustup check", "", "Check for Rust updates"),
    ("rustdoc", "FILE", "Make docs for one file"),
    ("rustfmt", "FILE", "Make one file neat"),
    ("cargo-clippy", "", "Clippy itself (cargo clippy runs it)"),
];

/// How many single-letter changes (add, remove, swap one letter) turn `a` into `b`.
/// This is the Levenshtein distance; it powers "did you mean".
pub(crate) fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    // `row[j]` = changes needed between the part of `a` seen so far and the first j letters of `b`.
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let replace = diagonal + usize::from(ca != *cb);
            diagonal = row[j + 1];
            row[j + 1] = replace.min(row[j] + 1).min(row[j + 1] + 1);
        }
    }
    row[b.len()]
}

/// Rust's own commands, which the other languages' modes don't have.
pub(crate) fn is_rust_only(name: &str) -> bool {
    let word = name.split(' ').next().unwrap_or("");
    let tools = ["cargo", "rustc", "rustup", "rustdoc", "rustfmt", "cargo-clippy"];
    tools.contains(&word) || (!["git", "pwd"].contains(&word) && PROGRAMS.iter().any(|(program, _, _)| *program == word))
}

/// The commands to show in this language: its own, the ones for everything, and your plugins'.
pub(crate) fn list(language: Mode) -> Vec<&'static Listed> {
    list_with(language, if language == Mode::Python { crate::python_words::WORDS } else { &[] })
}

type Listed = (&'static str, &'static str, &'static str);

fn list_with(language: Mode, words: &'static [Listed]) -> Vec<&'static Listed> {
    let own = if language == Mode::Python { crate::python::COMMANDS } else { crate::languages::of(language).map_or(&[][..], |language| language.commands) };
    let shared = COMMANDS.iter().filter(|(name, _, _)| shown(name) && !(language != Mode::Rust && (is_rust_only(name) || own.iter().any(|(own, _, _)| own == name))));
    own.iter().chain(words).chain(shared).chain(crate::community::plugin_commands()).collect()
}

/// The commands a click can run: the list without Python's own words.
pub(crate) fn clickable(language: Mode) -> Vec<&'static Listed> {
    list_with(language, &[])
}

/// These also work without the word after them.
const WORD_OPTIONAL: [&str; 3] = ["run", "theme", "color"];
/// A click only types these: publishing can't be taken back, git can do anything, and the rest needs your own words.
const ONLY_TYPED: [&str; 9] = ["agents", "cargo publish", "cargo yank", "cargo owner", "git", "ask", "askclaude", "askcodex", "note"];

/// What a click on `text` does when that is a command: run it, or only type it when you have to add something.
/// `again`: you ran exactly this before, so it runs with its own words too.
pub(crate) fn click_on(text: &str, commands: &[&'static Listed], again: bool) -> Option<Click> {
    let is = |name: &str| text.strip_prefix(name).is_some_and(|rest| rest.is_empty() || rest.starts_with(' '));
    let exact = commands.iter().find(|(name, _, _)| *name == text);
    let (_, args, _) = exact.or_else(|| commands.iter().find(|(name, _, _)| is(name)))?;
    let ready = if exact.is_some() { args.is_empty() || WORD_OPTIONAL.contains(&text) } else { again };
    Some(if ready && !ONLY_TYPED.iter().any(|name| is(name)) {
        Click::Run(text.to_string())
    } else {
        Click::Command(if exact.is_some() && !args.is_empty() { format!("{text} ") } else { text.to_string() })
    })
}

/// Is this line one of help's? (Other blue lines can have the same words, like a theme named rust.)
pub(crate) fn is_help(line: &str) -> bool {
    static LINES: std::sync::OnceLock<std::collections::HashSet<String>> = std::sync::OnceLock::new();
    LINES.get_or_init(|| HELP.iter().chain(crate::python::HELP).chain(crate::languages::ALL.iter().flat_map(|language| language.help)).map(|line| fill_in(line)).collect()).contains(line)
}

/// The commands in one line of help, like "add (crate)": what is on screen, and the click.
pub(crate) fn clicks_in_help(line: &str, commands: &[&'static Listed]) -> Vec<(String, Click)> {
    let pieces = line.split("  ").map(str::trim).filter(|piece| !piece.is_empty());
    let known = |piece: &str| {
        let name = piece.split(" (").next().unwrap_or(piece);
        commands.iter().any(|(command, _, _)| *command == name).then(|| click_on(name, commands, false))?.map(|click| (piece.to_string(), click))
    };
    pieces.filter_map(known).collect()
}

/// The commands in one line of an answer: `cargo run`, or a line of a code block. Not exit: that word is
/// often just part of the story, and a click on it would close Velora.
pub(crate) fn clicks_in_answer(line: &str, in_code: bool, commands: &[&'static Listed]) -> Vec<(String, Click)> {
    let pieces: Vec<&str> = if in_code { vec![line.trim()] } else { line.split('`').skip(1).step_by(2).collect() };
    let click = |piece: &str| click_on(piece, commands, false).filter(|_| !["exit", "quit"].contains(&piece)).map(|click| (piece.to_string(), click));
    pieces.into_iter().filter_map(click).collect()
}

/// The command closest to a misspelled word (at most 2 changes away), if any.
pub(crate) fn closest(word: &str, language: Mode) -> Option<&'static (&'static str, &'static str, &'static str)> {
    let word = word.trim_start_matches('/');
    if word.chars().count() < 3 {
        return None; // short words like "ls" are near too many commands
    }
    list(language)
        .into_iter()
        .map(|command| (distance(word, command.0), command))
        .filter(|(d, _)| *d <= 2)
        .min_by_key(|(d, _)| *d)
        .map(|(_, command)| command)
}

/// How to type a command, e.g. "new <name> [--lib]".
pub(crate) fn syntax(&(name, args, _): &(&str, &str, &str)) -> String {
    if args.is_empty() { name.to_string() } else { format!("{name} {}", fill_in(args)) }
}

/// Words you fill in, written in CAPITALS in the command table, are shown as "(question)".
pub(crate) fn fill_in(args: &str) -> String {
    let blank = |word: &str| word.len() > 1 && word.chars().all(|c| c.is_ascii_uppercase());
    args.split(' ').map(|word| if blank(word) { format!("({})", word.to_lowercase()) } else { word.to_string() }).collect::<Vec<_>>().join(" ")
}

/// What `why` asks. It teaches instead of fixing: the learner writes the code.
const WHY: &str = "Look at the last error on my screen. In simple words for a beginner: \
what does it mean, which file and line is it about, and what should I change? \
Give a hint or a tiny example, but don't write the fixed code for me. If there's no error, say so.";

/// Where help's lines about Rust end and the ones for every mode start.
const HELP_SHARED: usize = 18;

pub(crate) const HELP: &[&str] = &[
    "Type a command, e.g. run. Press Tab to see them all. Words in (brackets) are yours to fill in.",
    "Rust projects:",
    "  new NAME          make a new project, e.g. new hello",
    "  run               build your project and start it",
    "  build  release    build it (release = a fast, final version)",
    "  check  test       look for mistakes, or run your tests",
    "  bench  clean      time your code, or delete the build files",
    "Code quality:",
    "  fmt  clippy       make your code neat, or get tips",
    "  explain CODE      explain an error code, e.g. explain E0382",
    "  doc               make the docs and open them",
    "Crates (libraries):",
    "  add CRATE         add one            remove CRATE     take one out",
    "  search WORDS      find one           install CRATE    install a program",
    "  tree              show which crates use which (cargo update gets newer ones)",
    "Rust itself:",
    "  version  rustup   show your Rust version, or update Rust",
    "Other languages (each one works only in its own projects):",
    "  rust  python  javascript  java  c#  c++   go to that mode (Shift+Tab goes round)",
    "Claude and ChatGPT:",
    "  claude            open Claude Code (type rust there to come back)",
    "  codex             open Codex (type /quit there to come back)",
    "  remote  off       use Claude from your phone or claude.ai; remote off stops it",
    "  ask QUESTION      ask Claude, ChatGPT or both at once; they see your screen, files and notes",
    "  askclaude  askcodex   the same, but you choose who answers",
    "  why               explains your last error in simple words (you fix it)",
    "  agents TASK       a few agents work on it together; agents alone shows what they said",
    "  undo  redo        take back what the AI changed in your files, or change it again",
    "  newchat           start a new chat (it forgets the old one)",
    "  usage             how much of your limits you used",
    "  model  effort     pick the model, or how hard it thinks",
    "Community:",
    "  community         projects, plugins and extensions from other people",
    "  submit            send in your own",
    "  newplugin NAME    make a new plugin to start from",
    "  scan ZIP          check a zip for dangerous code before you use it",
    "Velora:",
    "  theme NAME        change the colours (type theme to see them all)",
    "  color NAME #HEX   pick your own colours, the logo too (color shows them all)",
    "  logo PICTURE      use any picture as the logo; logo reset brings the normal one back",
    "  share             zip your project for a friend (without the big target folder)",
    "  github            open Velora's open-source code on GitHub",
    "  changelog         what is new in each version",
    "  credits           who made Velora Terminal",
    "  update            get the newest version of Velora",
    "  downgrade         go back to an older version, e.g. downgrade 2.1.7",
    "  downloads         get Velora for Windows, Linux or macOS",
    "  guide             show the first-time guide again",
    "Plans:",
    "  notes             open NOTES.md to plan your project",
    "  note TEXT         add a line to NOTES.md",
    "All Rust tools:",
    "  cargo rustc rustup  type one and see every command in the Tab list",
    "Other:",
    "  cd FOLDER         go into a folder (cd .. goes back up)",
    "  pwd  git WORDS    show the folder, or run git",
    if WINDOWS { "  anything else     runs as a PowerShell command" } else { "  anything else     runs in the shell, like in any terminal" },
    "  clear  exit       clear the screen, or close",
    "  Ctrl+R            search the commands you typed before",
    "  Shift+Tab         the next mode: your languages, then claude and codex (if you have them)",
    "  drag the mouse    select text; then Ctrl+C copies it (Ctrl+V pastes)",
    "  Ctrl+A            select what you typed (type to replace it, Ctrl+C to copy it)",
    "  Esc twice         stop the running command, or else the AI",
    "  click a command   runs it (or only types it, when you have to add something)",
];

/// What one line of input asks for.
#[derive(Debug, PartialEq)]
pub(crate) enum Action {
    Remote(bool), // on or off
    Limits,
    NewChat,
    Theme(String),
    Color(String), // "", "reset" or "NAME #HEX"
    Logo(String), // "", "reset" or a picture file
    Share,
    GitHub,
    Why,
    Agents,
    /// undo (true) / redo (false): what the AIs changed in your files.
    Undo(bool),
    Guide,
    Changelog,
    Update,
    Credits,
    Switch(&'static str, Option<bool>), // ultracode or fast: on, off, or None to flip it
    Help,
    Clear,
    Exit,
    Claude,
    Rust,
    Python,
    NewPython(String),
    PythonCode(String), // a line of Python itself
    /// JavaScript, Java, C# or C++: go to its mode, make a project, or run a line of it.
    Go(Mode),
    NewProject(Mode, String),
    Code(Mode, String),
    /// Just a line to show, e.g. why this can't work here.
    Say(String),
    Codex,
    /// A question, answered in Velora's output. None: whoever you picked a model of.
    Ask(Option<Ai>, String),
    Community(crate::community::Tab),
    NewPlugin(String),
    Scan(String),
    /// model / effort: choose what ask uses.
    Model,
    Effort,
    /// downloads: Velora for another system.
    Downgrade(String),
    Downloads,
    /// notes: open NOTES.md. note TEXT: add a line to it.
    Notes,
    Note(String),
    Cd(String),
    Shell(String),
    /// A command was typed without the argument it needs; holds the usage line.
    Usage(&'static str),
    Unknown(String),
}

/// Turns what the user typed into an Action.
pub(crate) fn parse(input: &str) -> Action {
    let input = input.trim();
    let (word, arg) = match input.split_once(' ') {
        Some((word, arg)) => (word, arg.trim()),
        None => (input, ""),
    };
    // The "/" is optional: `/run` and `run` are the same command.
    let cmd = word.strip_prefix('/').unwrap_or(word);
    if arg.is_empty() && let Some(mode) = crate::languages::mode_named(cmd) {
        return Action::Go(mode);
    }
    match cmd {
        "help" => return Action::Help,
        "clear" => return Action::Clear,
        "exit" | "quit" => return Action::Exit,
        "claude" | "claudemode" => return Action::Claude,
        "remote" | "remotecontrol" => return Action::Remote(arg != "off"),
        "rust" => return Action::Rust,
        "python" | "pythonmode" if arg.is_empty() => return Action::Python,
        "cd" => return Action::Cd(arg.trim_matches(['"', '\'']).to_string()),
        "askclaude" | "askcodex" | "ask" if arg.is_empty() => return Action::Usage("ask QUESTION   e.g. ask what does &mut mean?"),
        "ask" => return Action::Ask(None, arg.to_string()),
        "askclaude" => return Action::Ask(Some(Ai::Claude), arg.to_string()),
        "askcodex" => return Action::Ask(Some(Ai::Codex), arg.to_string()),
        "codex" | "codexmode" => return Action::Codex,
        "community" | "projects" => return Action::Community(Tab::Projects),
        "plugins" => return Action::Community(Tab::Plugins),
        "extensions" => return Action::Community(Tab::Extensions),
        "submit" => return Action::Community(Tab::Submit),
        "newplugin" if arg.is_empty() => return Action::Usage("newplugin NAME   e.g. newplugin dice"),
        "newplugin" => return Action::NewPlugin(arg.to_string()),
        "scan" if arg.is_empty() => return Action::Usage("scan ZIP   e.g. scan C:\\Downloads\\game.zip (or drag the file in)"),
        "scan" => return Action::Scan(arg.trim_matches('"').to_string()),
        "model" => return Action::Model,
        "effort" => return Action::Effort,
        "usage" => return Action::Limits,
        "newchat" => return Action::NewChat,
        "why" => return Action::Why,
        "agents" | "agent" if arg.is_empty() => return Action::Agents,
        "agents" | "agent" => return Action::Ask(None, format!("{arg}\n\n{}", crate::agents::USE_AGENTS)),
        "undo" => return Action::Undo(true),
        "redo" => return Action::Undo(false),
        "guide" => return Action::Guide,
        "changelog" => return Action::Changelog,
        "credits" => return Action::Credits,
        "update" | "upgrade" => return Action::Update,
        "downgrade" => return Action::Downgrade(arg.to_lowercase()),
        "downloads" | "download" | "os" => return Action::Downloads,
        "theme" => return Action::Theme(arg.to_lowercase()),
        "color" | "colour" | "colors" | "colours" => return Action::Color(arg.to_lowercase()),
        "logo" => return Action::Logo(arg.trim_matches('"').to_string()),
        "share" => return Action::Share,
        "github" | "source" | "sourcecode" => return Action::GitHub,
        "ultracode" | "fastmode" | "fast" => {
            let name = if cmd == "ultracode" { "ultracode" } else { "fast" };
            let on = match arg {
                "on" => Some(true),
                "off" => Some(false),
                _ => None, // no word: flip it
            };
            return Action::Switch(name, on);
        }
        "notes" => return Action::Notes,
        "note" if arg.is_empty() => return Action::Usage("note TEXT   e.g. note use a Vec for the scores"),
        "note" => return Action::Note(arg.to_string()),
        // `rustup` alone is the update shortcut; `rustup show` etc. run as typed.
        "rustup" if !arg.is_empty() => return Action::Shell(input.to_string()),
        _ => {}
    }
    match PROGRAMS.iter().find(|(name, _, _)| *name == cmd) {
        Some((_, _, Some(usage))) if arg.is_empty() => Action::Usage(usage),
        Some((_, program, _)) if arg.is_empty() => Action::Shell(program.to_string()),
        Some((_, program, _)) => Action::Shell(format!("{program} {arg}")),
        // A command from a plugin you installed. Velora's own names always win.
        None if let Some(run) = crate::community::plugin_command(cmd, arg) => Action::Shell(run),
        // With a "/" it was meant as a Velora command; without one it's a normal shell line like `dir`.
        None if word.starts_with('/') => Action::Unknown(word.to_string()),
        None => Action::Shell(input.to_string()),
    }
}

/// Where `cd <dir>` should go: no folder or ~ means home, and ~\x means a folder inside home. The ways other
/// terminals write home work too: $HOME, %USERPROFILE%, cd /d. And downloads, desktop or documents work from anywhere.
fn cd_target(dir: &str) -> PathBuf {
    let dir = dir.strip_prefix("/d ").or(dir.strip_prefix("/D ")).unwrap_or(dir).trim().trim_matches(['"', '\'']);
    for name in ["$env:USERPROFILE", "%USERPROFILE%", "$HOME", "%HOMEPATH%"] {
        if let Some(rest) = dir.get(name.len()..).filter(|rest| dir[..name.len()].eq_ignore_ascii_case(name) && (rest.is_empty() || rest.starts_with(['/', '\\']))) {
            return home().join(rest.trim_start_matches(['/', '\\']));
        }
    }
    if ["downloads", "desktop", "documents"].contains(&dir.to_lowercase().as_str()) && !Path::new(dir).exists() {
        return home().join(dir);
    }
    if dir.is_empty() || dir == "~" {
        return home();
    }
    match dir.strip_prefix("~/").or_else(|| dir.strip_prefix("~\\")) {
        Some(rest) => home().join(rest),
        None => PathBuf::from(dir),
    }
}

/// The folder Claude Code starts in. Claude asks "Is this a project you trust?" for each folder, and for the
/// home folder it forgets the answer after every session. So home (or a folder above it, or a drive root)
/// becomes home\rust-practice, where "Yes" is remembered. Any other folder is used as it is.
fn claude_folder(cwd: &Path, home: &Path) -> PathBuf {
    let lower = |path: &Path| PathBuf::from(path.to_string_lossy().to_lowercase()); // Windows ignores case in paths
    if lower(home).starts_with(lower(cwd)) || cwd.parent().is_none() {
        home.join("rust-practice")
    } else {
        cwd.to_path_buf()
    }
}

/// claude_folder() for the current folder, made if it doesn't exist yet.
pub(crate) fn claude_dir() -> io::Result<PathBuf> {
    let folder = claude_folder(&std::env::current_dir()?, &home());
    std::fs::create_dir_all(&folder)?;
    Ok(folder)
}

/// The notes file for your project, in the current folder.
pub(crate) const NOTES: &str = "NOTES.md";

/// What a new NOTES.md starts with.
const NOTES_TEMPLATE: &str = "# My project notes\n\n## Project idea\n- \n\n## Next steps\n- \n\n## Questions\n- \n";

/// note TEXT: adds "- TEXT" as a new last line of the notes file (made if missing).
fn append_note(path: &Path, text: &str) -> io::Result<()> {
    use std::io::Write;
    // If the file doesn't end with a newline, start one, so the note gets its own line.
    let needs_newline = std::fs::read(path).is_ok_and(|bytes| !bytes.is_empty() && !bytes.ends_with(b"\n"));
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(file, "{}- {text}", if needs_newline { "\n" } else { "" })
}

/// Velora Terminal's own folder, where the log for Claude and the /rust flag live.
/// The "color" list: each of your colours, written in that colour (too-dark ones in gray, to stay readable).
pub(crate) fn color_lines() -> Vec<(String, Color)> {
    let colours = crate::mytheme::colours();
    crate::mytheme::SLOTS
        .iter()
        .zip(colours)
        .map(|((name, about, _), [r, g, b])| {
            let bright = 0.3 * r as f32 + 0.59 * g as f32 + 0.11 * b as f32;
            let shown = if bright < 60.0 { Color::Rgb(150, 150, 150) } else { Color::Rgb(r, g, b) };
            (format!("  {name:<11} {}  {about}", crate::mytheme::hex([r, g, b])), shown)
        })
        .collect()
}

/// Commands that need Claude: hidden from people without Claude Code and a paid plan.
const CLAUDE_COMMANDS: &[&str] = &["claude", "claudemode", "remote", "askclaude", "ultracode"];
/// Commands that need Codex.
const CODEX_COMMANDS: &[&str] = &["codex", "askcodex"];
/// Commands that need one of them.
const AI_COMMANDS: &[&str] = &["ask", "model", "effort", "usage", "why", "agents", "undo", "redo", "newchat", "fastmode"];

/// Should this command be shown? (Claude's only with Claude, ChatGPT's only with Codex.)
pub(crate) fn shown(name: &str) -> bool {
    let word = name.trim_start_matches('/').split(' ').next().unwrap_or("");
    let app = crate::plan::app(); // the free Claude app: only questions go there
    (crate::plan::ready() || !CLAUDE_COMMANDS.contains(&word) || (app && ["claudemode", "askclaude"].contains(&word)))
        && (crate::codex::ready() || !CODEX_COMMANDS.contains(&word))
        && (crate::plan::ready() || crate::codex::ready() || !AI_COMMANDS.contains(&word) || (app && ["ask", "model", "why"].contains(&word)))
}

const PAID_ONLY: &str = "That needs Claude Code and a Claude Pro, Max or Ultra plan: https://claude.com/pricing";

impl Action {
    /// What this needs and you don't have, as a line to show.
    pub(crate) fn missing(&self) -> Option<&'static str> {
        match self {
            // The free Claude app only answers questions. Everything else is Claude Code's, and that needs a paid plan.
            Action::Ask(_, question) if crate::plan::app() && !crate::codex::ready() && question.contains(crate::agents::USE_AGENTS) => Some(PAID_ONLY),
            Action::Effort | Action::Limits | Action::NewChat | Action::Switch(..) | Action::Agents if crate::plan::app() && !crate::codex::ready() => Some(PAID_ONLY),
            Action::Ask(Some(Ai::Claude), _) if crate::plan::app() => None,
            Action::Claude | Action::Remote(_) | Action::Ask(Some(Ai::Claude), _) | Action::Switch("ultracode", _) if !crate::plan::ready() => {
                Some(PAID_ONLY)
            }
            Action::Codex | Action::Ask(Some(Ai::Codex), _) if !crate::codex::ready() => {
                Some("That needs Codex, signed in with your ChatGPT account: https://developers.openai.com/codex (then open Velora again)")
            }
            Action::Ask(..) | Action::Model | Action::Effort | Action::Limits | Action::NewChat | Action::Why | Action::Switch(..) if !any_ai() => {
                Some("That needs Claude Code with a paid Claude plan (https://claude.com/pricing), or Codex signed in with ChatGPT.")
            }
            _ => None,
        }
    }
}

/// Is Claude Code on this computer? (In the usual place or on the PATH.)
pub(crate) fn claude_installed() -> bool {
    crate::os::claude().exists() || crate::os::find("claude").is_some()
}

impl App {
    /// The first-time guide: how to start with Rust here, and how Claude can help.
    pub(crate) fn guide(&mut self) {
        let lines = [
            "Welcome to Velora Terminal, a terminal made for learning Rust!",
            "",
            "Make your first Rust program in 3 steps:",
            "  1. new hello    makes a project called hello",
            "  2. cd hello     goes into its folder",
            "  3. run          builds it and runs it",
            "Your code is in hello\\src\\main.rs. Change it, save, and type run again.",
            "",
            "Tips: Tab shows every command · you can click things · Ctrl+R finds old commands · theme changes the colours",
        ];
        lines.iter().for_each(|line| self.say(line, ACCENT));
        self.say("", ACCENT);
        if claude_installed() {
            self.say("✓ Claude Code is on this computer. With a Claude Pro or Max plan it helps you learn Rust:", ACCENT);
            self.say("  ask (question)   ask anything, e.g. ask what is a Vec?", ACCENT);
            self.say("  why              Claude explains your last error simply", ACCENT);
            self.say("  Ask AI about this       click it under any error", ACCENT);
            self.say("  claude           open Claude Code itself (type velora to come back)", ACCENT);
        } else if crate::codex::program().is_some() {
            self.say("✓ Codex is on this computer. Signed in with ChatGPT, it helps you learn Rust: ask, why and codex mode.", ACCENT);
        } else {
            self.say("Claude Code isn't on this computer. If you have Claude Pro, install Claude Code", ACCENT);
            self.say("and Velora will use it to help you with Rust: ask, why, and Ask Claude under errors.", ACCENT);
        }
        self.say("", ACCENT);
        self.say("Type guide to see this again, or help for every command.", ACCENT);
    }
}

/// Notes one line about the screen in velora-log.txt (it is replaced each time), to help fix problems.
pub(crate) fn log(line: &str) {
    let _ = std::fs::create_dir_all(data_dir());
    let _ = std::fs::write(data_dir().join("velora-log.txt"), format!("{line}\n"));
}

/// What changed in each version, newest first (shown by `changelog`).
pub(crate) const CHANGELOG: [(&str, &[&str]); 62] = [
    ("2.9.0", &[
        "Four new modes: JavaScript, Java, C# and C++. Type javascript, java, c# or c++, or press Shift+Tab",
        "new, run and check work in each one, and errors show the file and line",
        "Each language stays in its own projects: a command never runs in another language's project, and new never makes one inside it",
        "Type a line of code, like console.log(5), and it runs",
    ]),
    ("2.8.1", &["The logo is cream on brown again, now with code written on the >_ and a line around it"]),
    ("2.8.0", &["A new logo: the >_ is now made of code", "It changes colour with your theme, in the terminal, on the taskbar and on the desktop"]),
    ("2.7.0", &[
        "Click an agent to see its whole chat and everything it does: what it was told, what it reads and runs, and what comes out",
        "It works while the agents are busy and after they're done. Esc goes back",
    ]),
    ("2.6.4", &["No more emojis", "The book command is gone"]),
    ("2.6.3", &["The bottom line only shows what you have: no Codex, no ChatGPT model; no Claude, no Claude model; neither, no effort"]),
    ("2.6.2", &["The model names in the bottom line are grey, like the rest of it"]),
    ("2.6.1", &[
        "While Claude or Codex works, just type to say more: no ask needed. Real commands still run",
        "The bottom line shows Claude's model and ChatGPT's next to each other, each in its own colour. Click one to change it",
    ]),
    ("2.6.0", &[
        "The option you're on is bold and blue in every list",
        "When Claude and Codex both work, each one has its own thinking animation in its own colour",
        "Helper agents of Claude and Codex can talk to each other while they work. You see it as Claude · name → name",
    ]),
    ("2.5.3", &["The line at the bottom is shorter: no more Shift+Tab text (Shift+Tab still works)"]),
    ("2.5.2", &["The brown logo is back. Only the dev theme has the grey one with a white >_"]),
    ("2.5.1", &["The logo is now grey with a white >_"]),
    ("2.5.0", &[
        "Claude and ChatGPT can work at the same time. ask lets you pick one, or both as a team",
        "Claude is always orange and Codex always blue, so you see who says what",
        "They can talk to each other: you see it as Claude → Codex. After 6 messages they stop, to save your limits",
        "No paid Claude plan? Velora sees that, and your questions open in the free Claude app, with Haiku or Sonnet",
        "New theme: dev, a soft dark grey (#1C1D23)",
        "Rust mode has its own colour now, a soft purple",
    ]),
    ("2.4.0", &["downgrade: go back to an older version of Velora. Pick it from the list, or type it: downgrade 2.1.7"]),
    ("2.3.0", &[
        "agents TASK: Claude or Codex puts a few agents on it at the same time. You see what each one is doing",
        "You see what the AI and its agents say to each other. agents alone (or a click) shows all of it",
        "When an agent wants to change a file, the card says which agent it is",
    ]),
    ("2.2.1", &["One effort list for Claude and ChatGPT: the separate ChatGPT effort is gone"]),
    ("2.2.0", &[
        "Velora works on Linux and macOS too, not only on Windows",
        "downloads: a page with Velora for Windows, Linux and macOS, for when you change to another system",
        "Send more messages while Claude or Codex is still busy: they wait, and go when it's done",
        "send now on a waiting message stops the answer and sends it right away; remove takes it out",
    ]),
    ("2.1.7", &["A Velora that is open tells you about a new version within about a minute, not only when you open it"]),
    ("2.1.6", &["Click a command to run it: in the Tab list, in help, in an answer, or one you ran before", "Every link, file and folder on the screen is underlined and opens with a click, also the ones ls shows and the folder at the top"]),
    ("2.1.5", &["undo takes back what Claude or Codex changed in your files, and redo changes it again", "The card where they ask for a change has pages, so you can read all of it before you say yes", "You can run other commands while Claude or Codex works", "Esc twice stops a command or an answer. Ctrl+C only copies now, it never stops anything", "Text you select with Shift is blue too"]),
    ("2.1.4", &["Paste a whole Python program in python mode and press Enter: it keeps its lines and runs", "Code you paste into a question for Claude or Codex keeps its lines too", "ChatGPT has its own effort: type effort and pick ChatGPT effort, under max", "Text you select turns blue", "The claude theme is now called default"]),
    ("2.1.3", &["Codex has its own blue: the whole screen changes colour in codex mode and while Codex answers", "Claude and Codex know your mode, model, effort, theme and Remote Control by themselves, and hear about it when you change one", "Their questions can have pages: go through them with the left and right arrows, and type your own answer right on the card", "community says which language each thing is for: Rust, Python or any", "Every red error has \"Ask AI about this\" under it, also cd and Python ones. It lets you pick Claude or Codex, and so does why", "cd knows $HOME, %USERPROFILE% and /d, and cd downloads works from anywhere"]),
    ("2.1.2", &["ask lets you pick who answers, Claude Code or Codex, when you have both"]),
    ("2.1.1", &["python mode runs Python itself: print(\"Hello\"), x = 5 and so on. Names you make stay until you close Velora", "Tab in python mode lists every word of Python, its modules and its tools, and says what each one does", "Velora finds Python even when it isn't on the PATH, and shows its version at the top in python mode", "Velora community has its own logo"]),
    ("2.1.0", &["community: projects, plugins and extensions from other people. Everything is scanned before you use it", "submit: send in your own, with a title and a description", "codex mode: Shift+Tab, codex and askcodex, if you have Codex", "model has the ChatGPT models too, and ask works with Claude or ChatGPT", "python mode: Shift+Tab or python. new, run, test and add work for Python, and each project keeps its own packages", "A program's question (like Your name?) shows before you answer it"]),
    ("2.0.10", &["The edge around the window keeps the theme's colour, so no black edge in light themes", "\"copied\" shows when you press Ctrl+C, not already when you select", "Money is shorter: $0 or $1.5 instead of $0.0000"]),
    ("2.0.9", &["Ctrl+C no longer closes Velora. It copies, or stops a running program; type exit to close"]),
    ("2.0.8", &["Copy: drag over any text, then Ctrl+C (it says how many chars)", "Paste: several lines at once no longer run one by one", "Changing the theme no longer minimises the window", "The tab's icon follows the theme right away, like the logo and the taskbar"]),
    ("2.0.7", &["The taskbar shows a new logo right away instead of the old one"]),
    ("2.0.6", &["The logo is now >_, made from Velora's V"]),
    ("2.0.5", &["The normal logo is now a cream V on brown"]),
    ("2.0.4", &["The compiler's warnings are red too"]),
    ("2.0.3", &["No more yellow: messages about mistakes are red, warnings are orange"]),
    ("2.0.2", &["Other models has a way back: Newest models"]),
    ("2.0.1", &["The message for a locked model is red, shorter, and shown once"]),
    ("2.0.0", &["Rusty Terminal is now called Velora Terminal, with a new V logo", "logo: use any picture as the logo", "The update window can show the whole changelog", "Click rust mode or claude mode to switch", "Fable models are grey and locked on Claude Pro (they need Max or Ultra)"]),
    ("1.11.3", &["Other apps (like Chrome) no longer end up under Velora's taskbar icon", "The taskbar shows your own logo colours with theme mine"]),
    ("1.11.2", &["rust mode and claude mode have their own colours", "The top shows the tokens and money used since you opened Velora", "An answer's price no longer includes the older questions in the chat"]),
    ("1.11.1", &["Opus 5.6 and Sonnet 5.6 replace Opus 5.5 and Sonnet 5.5"]),
    ("1.11.0", &["Shift+Tab switches to claude mode: just type to talk to Claude", "Sonnet 5.6 and Opus 5.6, and Other models with all the older ones"]),
    ("1.10.4", &["remote works again after its session was deleted"]),
    ("1.10.3", &["Long typing wraps onto more lines, so you see all of it"]),
    ("1.10.2", &["The model list goes from Haiku to Fable"]),
    ("1.10.1", &["github: opens Velora's open-source code on GitHub (the link is in credits too)"]),
    ("1.10.0", &["theme mine: pick your own hex colours, the logo too (type color)", "share: zip your project onto the Desktop for a friend"]),
    ("1.9.2", &["Click a file or folder Claude names to open it (VS Code, or File Explorer)", "Click a web link to open it in your browser"]),
    ("1.9.1", &["remote now runs in the background: you stay in Velora", "remote off stops it"]),
    ("1.9.0", &["Claude can make and change files for your project: you approve or deny each change", "remote: carry on with Claude from your phone or claude.ai", "Velora finds your Claude plan and congratulates you on Pro, Max or Ultra", "Claude's commands are hidden if you don't have Claude Code and a paid plan"]),
    ("1.8.1", &["The question card's title is just \"Claude asks\""]),
    ("1.8.0", &["Claude can ask you back: its question shows as a card like Claude Code's", "Pick with the arrows, a number or a click, or type your own answer"]),
    ("1.7.2", &["update now always means Velora's updater; type cargo update for newer crates"]),
    ("1.7.1", &["Velora is on GitHub under the MIT license", "No more folders that only work on Crumbs' computer"]),
    ("1.7.0", &["Updates: Velora tells you when a new version is out", "Type update (or click the notice), pick Update now or Not now, and watch the percent bar"]),
    ("1.6.1", &["Velora-Setup.exe: send it to friends, double-click it, and it installs everything", "The program file shows Velora's logo"]),
    ("1.6.0", &["Setup page (velora --setup): shortcuts, profile, and finds Rust and Claude Code", "Velora is in Windows Installed apps, with its own uninstall page", "Own taskbar button with the logo, in your theme's colours", "changelog and credits commands"]),
    ("1.5", &["The >_ logo as a real picture at the top, sized to your font", "Desktop and Start menu shortcuts whose icon follows the theme", "The tab is called Velora, and the gear emoji is gone", "Scrollbar and mouse wheel in the command list", "A first-time guide (type guide to see it again)"]),
    ("1.4", &["15 themes: claude, rust, ocean, light, dark, forest, grape, matrix, sunset, midnight, coffee, candy, neon, gold, snow", "The window's edges take the theme's colour"]),
    ("1.3.6", &["Ask Claude about this under every error"]),
    ("1.3.4", &["Themes, Ctrl+R history search, and click an error's --> line to open the file in VS Code"]),
    ("1.3", &["Click everything: commands, lists, the input and the model and effort", "why: Claude explains your last error simply", "Claude's star spinner, smoother"]),
    ("1.2", &["Red errors with an x, did-you-mean, simpler syntax", "ultracode and fastmode, usage with your 5-hour and weekly limits", "ask remembers your model, effort and the chat"]),
    ("1.0", &["Velora Terminal: a terminal for learning Rust, with Claude to help"]),
];

pub(crate) fn data_dir() -> PathBuf {
    home().join(".velora")
}

impl App {
    /// Does one Action. Returns true when the app should quit.
    pub(crate) fn handle(&mut self, action: Action, terminal: &mut DefaultTerminal) -> io::Result<bool> {
        if let Some(why) = action.missing() {
            self.say(why, ACCENT);
            return Ok(false);
        }
        match action {
            Action::Exit => return Ok(true),
            // Indented help lines start with command names, which ui.rs shows in blue.
            Action::Help => {
                let language = self.language;
                let own = if language == Mode::Python { crate::python::HELP } else { crate::languages::of(language).map_or(&HELP[1..HELP_SHARED], |language| language.help) };
                HELP[..1]
                .iter()
                .chain(own)
                .chain(&HELP[HELP_SHARED..])
                .filter(|line| !(language != Mode::Rust && ["  cargo rustc rustup", "All Rust tools:"].iter().any(|rust| line.starts_with(rust))))
                .filter(|line| shown(line.split_whitespace().next().unwrap_or("")))
                .for_each(|line| self.say(&fill_in(line), if line.starts_with("  ") { BLUE } else { TEXT }));
            }
            Action::Clear => {
                self.lines.clear();
                (self.answer_end, self.answer_open) = (0, false);
                self.other.iter_mut().for_each(|other| other.answer_end = 0);
            }
            Action::Rust if self.mode == crate::Mode::Rust => self.say("You're already in rust mode.", ACCENT),
            Action::Rust => {
                self.set_mode(crate::Mode::Rust);
                self.say("Rust mode: run, new and add are cargo's now.", ACCENT);
            }
            Action::Python if self.mode == crate::Mode::Python => self.say("You're already in python mode. Type rust to go back.", ACCENT),
            Action::Python => {
                self.set_mode(crate::Mode::Python);
                self.say("Python mode: run, new and add are for Python now. Type rust to go back.", ACCENT);
            }
            Action::Go(mode) if self.mode == mode => self.say(&format!("You're already in {} mode. Type rust to go back.", mode.name()), ACCENT),
            Action::Go(mode) => {
                self.set_mode(mode);
                if let Some(language) = crate::languages::of(mode) {
                    self.say(&format!("{0} mode: run and new are for {0} now, and only {0} projects. Type rust to go back.", language.name), ACCENT);
                }
            }
            Action::NewProject(mode, name) => {
                let made = crate::languages::of(mode).map(|language| language.new_project(Path::new(""), &name));
                match made {
                    Some(Ok(file)) => self.say(&format!("Made {name}. Type cd {name}, then run. Your code is in {file}."), ACCENT),
                    Some(Err(why)) => self.say(&format!("x {why}"), ERROR),
                    None => {}
                }
            }
            Action::Code(mode, code) => match crate::languages::of(mode).map(|language| language.typed(&code)) {
                _ if self.busy() => {}
                Some(Ok(line)) => self.shell(&line),
                Some(Err(e)) => self.say(&format!("x Could not write your code to a file: {e}"), ERROR),
                None => {}
            },
            Action::NewPython(name) => match crate::python::new_project(&name) {
                Ok(()) => self.say(&format!("Made {name}. Type cd {name}, then run. Your code is in main.py."), ACCENT),
                Err(why) => self.say(&format!("x {why}"), ERROR),
            },
            Action::Say(line) => self.say(&line, ACCENT),
            Action::Claude => self.open_claude(terminal)?,
            Action::Remote(true) if crate::remote::is_on() => self.say("Remote Control is already on. Type remote off to stop it.", ACCENT),
            Action::Remote(true) => {
                self.say("Starting Remote Control in the background…", ACCENT);
                crate::remote::start();
            }
            Action::Remote(false) if !crate::remote::is_on() => self.say("Remote Control isn't on.", ACCENT),
            Action::Remote(false) => crate::remote::stop(),
            // ask uses the saved model and effort; change them with the model and effort commands.
            Action::Ask(Some(who), question) => self.ask_who(who, &question),
            Action::Ask(None, question) => self.ask_either(&question),
            Action::Codex => self.open_codex(terminal)?,
            Action::Community(tab) => self.open_community(terminal, tab)?,
            Action::NewPlugin(name) => match crate::community::new_plugin(&name) {
                Ok(lines) => lines.iter().for_each(|line| self.say(line, ACCENT)),
                Err(why) => self.say(&format!("x {why}"), ERROR),
            },
            Action::Scan(file) => self.scan_file(Path::new(&file)),
            // why: a fixed question about the error on screen (it sees the last 100 lines).
            Action::Why => self.ask_either(WHY),
            Action::Agents => self.show_agents(),
            Action::Undo(back) => self.undo(back),
            Action::Guide => self.guide(),
            Action::Changelog => {
                self.say("What's new in Velora Terminal (newest first):", ACCENT);
                for (version, changes) in CHANGELOG {
                    self.say(&format!("v{version}"), BLUE);
                    changes.iter().for_each(|change| self.say(&format!("  • {change}"), Color::White));
                }
            }
            Action::Update => {
                if self.busy() || self.ai_busy() {
                    return Ok(false);
                }
                match crate::update::latest() {
                    Err(why) => self.say(&format!("Couldn't check for updates: {why}."), ERROR),
                    Ok(release) if !crate::update::is_newer(&release.version) => {
                        self.say(concat!("You have the newest version (v", env!("CARGO_PKG_VERSION"), ")."), ACCENT)
                    }
                    Ok(release) => {
                        let _ = ratatui::crossterm::execute!(io::stdout(), ratatui::crossterm::event::DisableMouseCapture);
                        ratatui::restore();
                        if crate::update::run(&self.theme, &release, false)? {
                            return Ok(true); // close; main starts the new version
                        }
                        self.come_back(terminal)?;
                        self.say("No update for now. Type update whenever you want it.", ACCENT);
                    }
                }
            }
            Action::Downgrade(wanted) => {
                if self.busy() || self.ai_busy() {
                    return Ok(false);
                }
                match crate::update::older_versions(&wanted) {
                    Err(why) => self.say(&format!("Couldn't go back: {why}."), ERROR),
                    Ok(releases) => {
                        let _ = ratatui::crossterm::execute!(io::stdout(), ratatui::crossterm::event::DisableMouseCapture);
                        ratatui::restore();
                        if crate::update::downgrade(&self.theme, &releases, false)? {
                            return Ok(true); // close; main starts the older version
                        }
                        self.come_back(terminal)?;
                        self.say(concat!("You still have v", env!("CARGO_PKG_VERSION"), "."), ACCENT);
                    }
                }
            }
            Action::Downloads => {
                let _ = ratatui::crossterm::execute!(io::stdout(), ratatui::crossterm::event::DisableMouseCapture);
                ratatui::restore();
                let picked = crate::update::downloads(&self.theme)?;
                self.come_back(terminal)?;
                match picked {
                    Some((system, link, Ok(()))) => self.say(&format!("Opening Velora for {system} in your browser: {link}"), ACCENT),
                    Some((_, link, Err(e))) => self.say(&format!("x Could not open {link}: {e}"), ERROR),
                    None => {}
                }
            }
            Action::Credits => {
                self.say(concat!("Velora Terminal v", env!("CARGO_PKG_VERSION")), ACCENT);
                self.say("Made by Crumbs, who built everything.", ACCENT);
                self.say("A terminal for learning Rust, with Claude or ChatGPT to help when you get stuck.", ACCENT);
                self.say("Open source on GitHub: https://github.com/crumbsssssss/velora-terminal", ACCENT);
            }
            Action::Theme(name) => match crate::community::theme_names().into_iter().chain(crate::ui::THEMES.map(|(theme, _)| theme.to_string())).find(|theme| *theme == if name == "claude" { "default" } else { &name }) {
                Some(theme) => {
                    self.use_theme(&theme);
                    self.say(&format!("Theme: {theme}"), ACCENT);
                }
                None => {
                    self.say("Pick a theme, e.g. theme rust:", ACCENT);
                    for (theme, about) in crate::ui::THEMES {
                        self.say(&format!("  {theme:<9} {about}"), BLUE);
                    }
                    for theme in crate::community::theme_names() {
                        self.say(&format!("  {theme:<9} an extension you added"), BLUE);
                    }
                }
            },
            Action::Color(arg) => {
                let words: Vec<&str> = arg.split_whitespace().collect();
                match words[..] {
                    [] => {
                        self.say("Your own colours (theme mine). Change one like this: color accent #ff8800", ACCENT);
                        for (line, color) in color_lines() {
                            self.say(&line, color);
                        }
                        self.say("color reset goes back to the start. Get hex codes from any colour picker online.", ACCENT);
                    }
                    ["reset"] => match crate::mytheme::reset() {
                        Ok(()) => {
                            self.use_theme("mine");
                            self.say("Your colours are back to the start. Theme: mine", ACCENT);
                        }
                        Err(e) => self.say(&format!("x Could not save your colours: {e}"), ERROR),
                    },
                    [name, value] => match crate::mytheme::set(name, value) {
                        Ok(()) => {
                            self.use_theme("mine");
                            let hex = crate::mytheme::parse_hex(value).map(crate::mytheme::hex).unwrap_or_default();
                            self.say(&format!("{name} is now {hex}. Theme: mine"), ACCENT);
                        }
                        Err(why) => self.say(&format!("x {why}"), ERROR),
                    },
                    _ => self.say("Use it like this: color accent #ff8800 (type color to see every name)", ACCENT),
                }
            }
            Action::Logo(file) => self.change_logo(&file),
            Action::Share => self.share(),
            Action::GitHub => {
                let link = concat!("https://github.com/", "crumbsssssss/velora-terminal");
                match crate::os::open_link(link) {
                    Ok(_) => self.say(&format!("Opening {link} in your browser… Velora is open source (MIT licence)."), ACCENT),
                    Err(e) => self.say(&format!("x Could not open the link: {e}"), ERROR),
                }
            }
            Action::NewChat if self.ai_busy() => {}
            Action::NewChat => {
                let _ = std::fs::remove_file(crate::ask::chat_path());
                let _ = std::fs::remove_file(crate::codex::chat_path());
                for who in [Ai::Claude, Ai::Codex] {
                    let _ = std::fs::remove_file(crate::ask::told_path(who));
                }
                self.say("New chat: what you asked before is forgotten.", ACCENT);
            }
            Action::Model => self.open_picker(Pick::Model, None),
            Action::Effort => self.open_picker(Pick::Effort, None),
            Action::Limits => {
                let none = || "no usage yet: it updates each time you ask something".to_string();
                if crate::plan::ready() {
                    self.say(&format!("Claude: {}", crate::ask::usage_line().unwrap_or_else(none)), ACCENT);
                }
                if crate::codex::ready() {
                    self.say(&format!("ChatGPT: {}", crate::codex::usage_line().unwrap_or_else(none)), ACCENT);
                }
            }
            Action::Switch(name, on) => match crate::ask::switch(name, on) {
                Ok(on) => self.say(&format!("{} {}", if name == "fast" { "Fast mode" } else { "Ultracode" }, if on { "on" } else { "off" }), ACCENT),
                Err(e) => self.say(&format!("x Could not save the setting: {e}"), ERROR),
            },
            Action::Notes => self.open_notes(),
            Action::Note(text) => match append_note(Path::new(NOTES), &text) {
                Ok(()) => self.say(&format!("Added to {NOTES}: - {text}"), ACCENT),
                Err(e) => self.say(&format!("Could not write {NOTES}: {e}"), Color::LightRed),
            },
            Action::Cd(dir) => {
                if let Err(e) = std::env::set_current_dir(cd_target(&dir)) {
                    let why = if e.kind() == io::ErrorKind::NotFound { "there's no folder with that name here. Type ls to see what is".into() } else { e.to_string() };
                    self.say(&format!("x cd {dir}: {why}."), ERROR);
                }
            }
            Action::Shell(cmd) => self.shell(&cmd),
            Action::PythonCode(code) => self.python_code(&code),
            Action::Usage(usage) => self.say(&format!("This command needs more. Usage: {usage}"), ERROR),
            Action::Unknown(cmd) => {
                let word = cmd.trim_start_matches('/');
                match closest(word, self.language) {
                    Some(command) => self.say(
                        &format!("x Unknown command '{word}'. Did you mean {}?  Usage: {}", command.0, syntax(command)),
                        ERROR,
                    ),
                    None => self.say(&format!("x Unknown command '{word}'. Type help to see them all."), ERROR),
                }
            }
        }
        Ok(false)
    }

    /// Gives a line to the Python that stays open. A project with its own packages has its own Python.
    fn python_code(&mut self, code: &str) {
        let folder = std::env::current_dir().unwrap_or_default();
        let Some(python) = crate::python::for_folder(&folder) else { return self.say(crate::python::MISSING, ERROR) };
        if self.busy() {
            return;
        }
        if self.python_session.as_ref().is_some_and(|(used, _)| *used != python) && !self.python_names.is_empty() {
            self.say("This folder uses another Python, so the names you made before are gone.", ACCENT);
        }
        let open = self.python_session.take().filter(|(used, _)| *used == python).map(|(_, mut running)| running.stays().then_some(running));
        let mut running = match open.flatten() {
            Some(running) => running,
            None => match crate::python::session(&python) {
                Ok(running) => running,
                Err(e) => return self.say(&format!("Could not start Python: {e}"), ERROR),
            },
        };
        running.send_line(&serde_json::json!({"folder": folder, "code": code}).to_string());
        self.session_python = python;
        self.ran_in = Mode::Python;
        self.running = Some(running);
    }

    /// Starts a command in the background; main.rs shows its output as it comes.
    pub(crate) fn shell(&mut self, cmd: &str) {
        if self.busy() {
            return;
        }
        match crate::runner::start(cmd, self.language == Mode::CSharp) {
            Ok(running) => (self.running, self.ran_in) = (Some(running), self.language),
            Err(e) => self.say(&format!("Could not start {}: {e}", crate::os::SHELL), Color::LightRed),
        }
    }

    /// True (and says so) when a program is already running.
    /// Only one program at a time, so it is clear where typed lines and output belong.
    pub(crate) fn busy(&mut self) -> bool {
        if self.running.is_some() {
            self.say("A program is still running. Wait for it, or press Esc twice to stop it.", Color::LightRed);
        }
        self.running.is_some()
    }

    /// The same for Claude or Codex, which can work next to your commands. Says so if it's busy.
    pub(crate) fn ai_busy(&mut self) -> bool {
        let names = self.workers();
        if !names.is_empty() {
            self.say(&format!("{names} {} still answering. Wait, or press Esc twice to stop.", if names.contains(' ') { "are" } else { "is" }), Color::LightRed);
        }
        !names.is_empty()
    }

    /// notes: opens NOTES.md (made from a small template if missing) in the usual editor (Notepad on Windows).
    fn open_notes(&mut self) {
        let path = Path::new(NOTES);
        if !path.exists() {
            if let Err(e) = std::fs::write(path, NOTES_TEMPLATE) {
                return self.say(&format!("Could not make {NOTES}: {e}"), Color::LightRed);
            }
        }
        // It gets its own window; we don't wait for it to close.
        match crate::os::edit(path) {
            Ok(_) => self.say(&format!("Opened {NOTES} in your text editor. Save it there; ask reads it."), ACCENT),
            Err(e) => self.say(&format!("Could not open your text editor: {e}"), Color::LightRed),
        }
    }

    /// Claude mode: Claude Code (with all its own commands) takes over this window.
    /// Typing velora (or /exit) in Claude brings Velora Terminal back.
    /// Switches to a theme: the screen, the window, the logo, the icons and the taskbar button.
    pub(crate) fn use_theme(&mut self, theme: &str) {
        self.theme = theme.to_string();
        crate::ui::window_background(theme);
        self.show_logo();
        let _ = std::fs::create_dir_all(data_dir());
        let _ = std::fs::write(data_dir().join("theme.txt"), theme);
    }

    /// Puts a changed logo everywhere: the screen, the icon, the shortcuts and the taskbar button.
    fn show_logo(&mut self) {
        let icon = crate::logo::update_icons(&self.theme, false);
        crate::taskbar::apply(&icon);
        self.logo_cache.1.clear(); // make the picture again
        self.logo_dirty = true;
    }

    /// logo: any picture as the logo, or reset for Velora's own.
    fn change_logo(&mut self, file: &str) {
        match file {
            "" => {
                self.say(&format!("Type logo and a picture file, e.g. logo {} (or drag the file in).", if WINDOWS { "C:\\Pictures\\cat.png" } else { "~/Pictures/cat.png" }), ACCENT);
                self.say("logo reset brings Velora's logo back. Its colours: theme mine, then color logo #HEX and color mark #HEX.", ACCENT);
            }
            "reset" => {
                crate::logo::use_default();
                self.show_logo();
                self.say("The logo is Velora's own again.", ACCENT);
            }
            _ => {
                let path = match file.strip_prefix('~') {
                    Some(rest) => home().join(rest.trim_start_matches(['\\', '/'])),
                    None => std::path::absolute(file).unwrap_or_else(|_| file.into()),
                };
                if !path.is_file() {
                    return self.say(&format!("x There's no file {}", path.display()), ERROR);
                }
                match crate::logo::use_picture(&path) {
                    Ok(()) => {
                        self.show_logo();
                        self.say(if WINDOWS { "That's your logo now: here, on the desktop and in the taskbar. logo reset brings the normal one back." } else { "That's your logo now. logo reset brings the normal one back." }, ACCENT);
                    }
                    Err(why) => self.say(&format!("x Could not use it: {why}"), ERROR),
                }
            }
        }
    }

    /// share: zips this project onto your Desktop, without target (big, and rebuilt anyway) and .git.
    fn share(&mut self) {
        let Ok(folder) = std::env::current_dir() else { return };
        let Some(name) = folder.file_name().map(|n| n.to_string_lossy().to_string()) else { return };
        if !folder.join("Cargo.toml").exists() && !crate::python::is_project(&folder) && crate::languages::project(&folder).is_none() {
            return self.say("Go into a project first (cd NAME), then type share.", ACCENT);
        }
        let desktop = desktop();
        let zip = desktop.join(format!("{name}.zip"));
        match zip_folder(&folder, &zip) {
            Ok(()) => self.say(
                &format!("Zipped {name} to {} (without target and .git). Send it to a friend: they unzip it, go into it and type run.", zip.display()),
                ACCENT,
            ),
            Err(e) => self.say(&format!("x Could not zip it: {e}"), ERROR),
        }
    }

    /// Back into Velora's screen after a full-window page (an update, the congratulations).
    pub(crate) fn come_back(&mut self, terminal: &mut DefaultTerminal) -> io::Result<()> {
        *terminal = ratatui::init();
        let _ = ratatui::crossterm::execute!(io::stdout(), ratatui::crossterm::event::EnableMouseCapture);
        crate::ui::window_background(&self.theme);
        let _ = ratatui::crossterm::execute!(io::stdout(), ratatui::crossterm::terminal::SetTitle("Velora Terminal"));
        self.logo_dirty = true;
        terminal.clear()
    }

    /// Saves the screen so Claude or Codex can read what happened here. Gives the note that tells them so.
    pub(crate) fn save_log(&mut self, who: Ai, back: &str) -> io::Result<String> {
        let dir = data_dir();
        std::fs::create_dir_all(&dir)?;
        let log = dir.join("log.txt");
        let text: String = self.lines.iter().map(|(line, _)| format!("{line}\n")).collect();
        std::fs::write(&log, text)?;
        Ok(format!(
            "The user switched here from Velora Terminal, their terminal app for learning Rust and Python. Everything it \
             showed this session (their commands and output, including compiler errors) is in {}. Read that \
             file when they ask about what happened there. They are learning {}: explain simply. To go back to Velora \
             they type {back}. Their settings in Velora: {}.",
            log.display(),
            self.language(),
            self.settings(who).join(", ")
        ))
    }

    fn open_claude(&mut self, terminal: &mut DefaultTerminal) -> io::Result<()> {
        // Claude takes over the whole window, so a running program's output would get mixed in.
        if self.busy() || self.ai_busy() {
            return Ok(());
        }
        let note = self.save_log(Ai::Claude, "velora or /velora (or /exit)")?;
        let dir = data_dir();
        // A hook that runs this same program when a prompt is sent: on rust it drops a flag file.
        // The settings go in a file: passed as text on the command line, Windows mangles the quotes.
        let flag = dir.join("go-rust");
        let _ = std::fs::remove_file(&flag);
        let settings = dir.join("claude-settings.json");
        let mut json = hook_settings(&std::env::current_exe()?.display().to_string());
        if crate::ask::is_on("fast") {
            json = json.replacen('{', r#"{"fastMode":true,"#, 1);
        }
        std::fs::write(&settings, json)?;

        let folder = claude_dir()?;
        // Say why when it isn't the current folder: Claude can't remember trusting the home folder.
        let why = if std::env::current_dir().ok() == Some(folder.clone()) { "" } else { " (not home, so Claude remembers you trust it)" };
        let intro = format!("Claude mode in {}{why}. All of Claude's commands work here. Type velora to go back.\n", folder.display());
        let start = |program: &Path| {
            Command::new(program)
                .current_dir(&folder)
                .arg("--settings")
                .arg(&settings)
                .arg("--append-system-prompt")
                .arg(&note)
                .env("FORCE_COLOR", "3") // full colour, even if Claude can't tell the terminal supports it
                .env("COLORTERM", "truecolor")
                .spawn()
        };
        // Claude's installer puts it in ~\.local\bin, which isn't always on PATH.
        let local = crate::os::claude();
        self.take_over(terminal, "Claude Code", &intro, Some(&flag), || start("claude".as_ref()).or_else(|e| if local.exists() { start(&local) } else { Err(e) }))
    }

    /// Gives this window to another program (Claude Code or Codex) until it ends, or until `flag`
    /// appears, and then brings Velora's screen back.
    pub(crate) fn take_over(&mut self, terminal: &mut DefaultTerminal, name: &str, intro: &str, flag: Option<&Path>, start: impl FnOnce() -> io::Result<std::process::Child>) -> io::Result<()> {
        let _ = ratatui::crossterm::execute!(io::stdout(), ratatui::crossterm::event::DisableMouseCapture);
        crate::ui::window_background("default");
        crate::ui::selection_colour(None); // it uses the window's own colours
        ratatui::restore();
        // It switches the window's keyboard into special modes; save them so we can put them back.
        let input_mode = crate::os::keyboard_mode();
        println!("{intro}");
        let result = start().and_then(|mut program| loop {
            // Wait for it to exit by itself (/exit), or close it when velora was typed.
            if program.try_wait()?.is_some() {
                return Ok(());
            }
            if let Some(flag) = flag.filter(|flag| flag.exists()) {
                let _ = std::fs::remove_file(flag);
                program.kill()?;
                program.wait()?;
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        });

        // It may have been closed mid-way, so undo the keyboard and mouse modes it left on.
        reset_terminal();
        crate::os::set_keyboard_mode(input_mode);
        self.come_back(terminal)?;
        // Throw away keys pressed while it was closing, so they don't land in the input box.
        while ratatui::crossterm::event::poll(std::time::Duration::ZERO)? {
            ratatui::crossterm::event::read()?;
        }
        match result {
            Ok(()) => self.say(&format!("Back in {} mode.", self.mode.name()), ACCENT),
            Err(e) if e.kind() == io::ErrorKind::NotFound && name == "Claude Code" => self.say(
                "Claude Code isn't installed (no `claude` command found). Get it from https://claude.com/claude-code",
                Color::LightRed,
            ),
            Err(e) => self.say(&format!("Could not start {name}: {e}"), Color::LightRed),
        }
        Ok(())
    }
}

/// Your Desktop, also when OneDrive keeps it.
pub(crate) fn desktop() -> PathBuf {
    ["OneDrive\\Desktop", "Desktop"].map(|d| home().join(d)).into_iter().find(|d| d.exists()).unwrap_or_else(home)
}

/// The tar that comes with Windows and macOS, which also makes and opens zip files. (Linux has another one:
/// there zip and unzip do that.)
pub(crate) fn tar() -> Command {
    let mut tar = if WINDOWS {
        Command::new(PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into())).join("System32").join("tar.exe"))
    } else {
        Command::new("tar")
    };
    tar.stdin(std::process::Stdio::null());
    tar
}

/// True on Linux, where zips need the programs zip and unzip.
pub(crate) const ZIP_PROGRAMS: bool = !WINDOWS && !crate::os::MAC;
pub(crate) const NO_ZIP: &str = "zip and unzip aren't on this computer. Install them first, e.g. sudo apt install zip unzip";

/// Zips a folder, without what gets made again anyway (target, .venv) and .git.
pub(crate) fn zip_folder(folder: &Path, zip: &Path) -> Result<(), String> {
    let _ = std::fs::remove_file(zip); // a fresh zip, not one added to
    // What the project's language can make again (node_modules, bin). Only its own: in Rust, bin can be code.
    let made = crate::languages::project(folder).map_or(Vec::new(), |(_, modes)| modes);
    let made: Vec<&str> = made.into_iter().filter_map(crate::languages::of).flat_map(|language| language.made).copied().collect();
    let (above, name) = (folder.parent().unwrap_or(folder), folder.file_name().unwrap_or_default());
    if ZIP_PROGRAMS {
        // -y keeps links as links. "./" so a folder called -x isn't read as an option.
        let made = Command::new("zip")
            .args(["-q", "-r", "-y"])
            .arg(zip)
            .arg(Path::new(".").join(name))
            .args(["-x", "*/target/*", "*/.git/*", "*/.venv/*", "*/__pycache__/*"])
            .args(made.iter().map(|name| format!("*/{name}/*")))
            .current_dir(above)
            .stdin(std::process::Stdio::null())
            .output()
            .map_err(|_| NO_ZIP.to_string())?;
        return if made.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&made.stdout).trim().to_string()) };
    }
    let made = tar()
        .args(["-a", "-c", "-f"]) // -a picks the format from ".zip"
        .arg(zip)
        .args(["--exclude=target", "--exclude=.git", "--exclude=.venv", "--exclude=__pycache__"])
        .args(made.iter().map(|name| format!("--exclude={name}")))
        .arg("-C")
        .arg(above)
        .arg(name)
        .output()
        .map_err(|e| e.to_string())?;
    if made.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&made.stderr).trim().to_string()) }
}

/// Turns off the modes Claude leaves on when it is closed mid-way, which otherwise make keys
/// arrive as codes like "[97;5u" and mouse moves like "[<35;24;41M":
/// kitty keyboard keys, mouse tracking, focus and paste reports, special arrow keys.
fn reset_terminal() {
    use std::io::Write;
    let codes = concat!(
        "\x1b[=0;1u\x1b[<10u",                                     // kitty keyboard: no flags, pop its stack
        "\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1006l\x1b[?1015l", // mouse tracking off
        "\x1b[?1004l\x1b[?2004l",                                  // focus and paste reports off
        "\x1b[?1l\x1b>\x1b[>4;0m",                                 // normal arrow keys and keypad
        "\x1b[?25h",                                               // show the cursor
    );
    let mut out = io::stdout();
    let _ = out.write_all(codes.as_bytes());
    let _ = out.flush();
}

/// The --settings JSON for Claude: each prompt is sent to `"<exe>" --rust-hook`,
/// and Claude's status line (under the input box) comes from `"<exe>" --statusline`.
fn hook_settings(exe: &str) -> String {
    // The commands go inside JSON strings, so \ and " must be escaped there.
    let escape = |text: String| text.replace('\\', "\\\\").replace('"', "\\\"");
    let hook = escape(format!("\"{exe}\" --rust-hook"));
    let status = escape(format!("\"{exe}\" --statusline"));
    format!(
        r#"{{"hooks":{{"UserPromptSubmit":[{{"hooks":[{{"type":"command","command":"{hook}"}}]}}]}},"statusLine":{{"type":"command","command":"{status}"}}}}"#
    )
}

/// Run by Claude Code to draw its status line while in Claude mode.
pub(crate) fn status_line() -> io::Result<()> {
    // Claude sends session info as JSON on stdin: the cost so far, and (in newer versions) your limits.
    let mut text = String::new();
    io::Read::read_to_string(&mut io::stdin(), &mut text)?;
    let json: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    let mut line = String::from("Velora Terminal · type velora to go back");
    let window = &json["context_window"];
    if let (Some(input), Some(output)) = (window["total_input_tokens"].as_u64(), window["total_output_tokens"].as_u64()) {
        line += &format!(" · {} tokens", input + output);
    }
    if let Some(usd) = json["cost"]["total_cost_usd"].as_f64() {
        line += &format!(" · {}", crate::ui::money(usd));
    }
    let limits = &json["rate_limits"];
    match (limits["five_hour"]["used_percentage"].as_f64(), limits["seven_day"]["used_percentage"].as_f64()) {
        (Some(five), Some(week)) => line += &format!(" · 5h {five:.0}% · week {week:.0}%"),
        _ => {
            if let Some(usage) = crate::ask::usage_line() {
                line += &format!(" · {usage}");
            }
        }
    }
    println!("{line}");
    Ok(())
}

/// Run by Claude Code's hook (see open_claude) each time a prompt is sent in Claude mode.
/// On rust it leaves a flag for Velora Terminal and blocks the prompt (exit code 2), so no message reaches Claude.
pub(crate) fn rust_hook() -> io::Result<()> {
    let mut json = String::new();
    io::Read::read_to_string(&mut io::stdin(), &mut json)?;
    if prompt_is_rust(&json) {
        std::fs::write(data_dir().join("go-rust"), "")?;
        eprintln!("Going back to rust mode...");
        std::process::exit(2);
    }
    Ok(())
}

/// True when the hook's JSON says the prompt is `rust` or `/rust`.
// shortcut: reads the "prompt" field by hand instead of a JSON library; fine for one short field.
fn prompt_is_rust(json: &str) -> bool {
    let prompt = json
        .split("\"prompt\"")
        .nth(1)
        .and_then(|rest| rest.trim_start().strip_prefix(':'))
        .and_then(|rest| rest.trim_start().strip_prefix('"'))
        .and_then(|rest| rest.split('"').next())
        .unwrap_or("");
    // A typed newline or tab arrives as \n or \t inside the JSON.
    let prompt = prompt.replace("\\n", " ").replace("\\r", " ").replace("\\t", " ");
    let prompt = prompt.trim();
    ["rust", "/rust", "velora", "/velora", "rusty", "/rusty"].contains(&prompt) || prompt.starts_with("/rust ") || prompt.starts_with("/velora ") || prompt.starts_with("/rusty ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slash_is_optional() {
        for (with, without) in [("/run", "run"), ("/help", "help"), ("/claude", "claude")] {
            assert_eq!(parse(with), parse(without));
        }
        assert_eq!(parse("new hello"), Action::Shell("cargo new hello".into()));
        assert_eq!(parse("version"), parse("/version"));
    }

    #[test]
    fn parses_every_command() {
        assert_eq!(parse("/help"), Action::Help);
        assert_eq!(parse("/clear"), Action::Clear);
        assert_eq!(parse("exit"), Action::Exit);
        assert_eq!(parse("/quit"), Action::Exit);
        assert_eq!(parse("/claude"), Action::Claude);
        assert_eq!(parse("claudemode"), Action::Claude);
        assert_eq!(parse("/rust"), Action::Rust);
        assert_eq!(parse("/run"), Action::Shell("cargo run".into()));
        assert_eq!(parse("/run -- 5"), Action::Shell("cargo run -- 5".into()));
        assert_eq!(parse("/new hello --lib"), Action::Shell("cargo new hello --lib".into()));
        assert_eq!(parse("release"), Action::Shell("cargo build --release".into()));
        assert_eq!(parse("/doc"), Action::Shell("cargo doc --open".into()));
        assert_eq!(parse("/add rand"), Action::Shell("cargo add rand".into()));
        assert_eq!(parse("/explain E0382"), Action::Shell("rustc --explain E0382".into()));
        assert_eq!(parse("/git status"), Action::Shell("git status".into()));
        assert_eq!(parse("git log --oneline"), Action::Shell("git log --oneline".into()));
        assert_eq!(parse("ask what is a crate?"), Action::Ask(None, "what is a crate?".into()));
        assert_eq!(parse("/askclaude  why?"), Action::Ask(Some(Ai::Claude), "why?".into()));
        assert_eq!(parse("askcodex why?"), Action::Ask(Some(Ai::Codex), "why?".into()));
        assert_eq!(parse("submit"), Action::Community(Tab::Submit));
        assert_eq!(parse("model"), Action::Model);
        assert_eq!(parse("fastmode on"), Action::Switch("fast", Some(true)));
        assert_eq!(parse("ultracode off"), Action::Switch("ultracode", Some(false)));
        assert_eq!(parse("fast"), Action::Switch("fast", None));
        assert_eq!(parse("/effort"), Action::Effort);
        assert_eq!(parse("notes"), Action::Notes);
        assert_eq!(parse("note try a HashMap"), Action::Note("try a HashMap".into()));
        assert_eq!(parse("rustup"), Action::Shell("rustup update".into()));
        assert_eq!(parse("rustup show"), Action::Shell("rustup show".into()));
        assert_eq!(parse("cargo build --release"), Action::Shell("cargo build --release".into()));
        // Every Velora command in the Tab-completion list is known, with or without the slash.
        // (The full cargo/rustc/rustup entries are plain shell commands, so they are skipped.)
        let tools = ["cargo", "rustc", "rustdoc", "rustfmt", "cargo-clippy"];
        for (cmd, _, _) in COMMANDS.iter().filter(|(name, _, _)| !name.contains(' ') && !tools.contains(name)) {
            assert!(!matches!(parse(&format!("/{cmd}")), Action::Unknown(_)), "{cmd}");
            assert!(*cmd == "pwd" || !matches!(parse(cmd), Action::Shell(s) if s == *cmd), "{cmd}"); // (pwd is the same word on Linux)
        }
        // And every program command is in that list.
        for (name, _, _) in PROGRAMS {
            assert!(COMMANDS.iter().any(|(cmd, _, _)| *cmd == name), "{name}");
        }
    }

    #[test]
    fn did_you_mean_finds_typos() {
        assert_eq!(distance("buld", "build"), 1);
        assert_eq!(distance("rnu", "run"), 2);
        assert_eq!(distance("", "abc"), 3);
        assert_eq!(distance("same", "same"), 0);
        for (typo, meant) in [("buld", "build"), ("clipy", "clippy"), ("claud", "claude"), ("rnu", "run"), ("/tset", "test")] {
            assert_eq!(closest(typo, Mode::Rust).map(|c| c.0), Some(meant), "{typo}");
        }
        assert_eq!(closest("cargos", Mode::Rust).map(|c| c.0), Some("cargo"));
        assert_eq!(closest("rustcc", Mode::Rust).map(|c| c.0), Some("rustc"));
        assert_eq!(closest("xyzzy", Mode::Rust), None);
        assert_eq!(closest("ls", Mode::Rust), None);
        assert_eq!(syntax(&("add", "<crate>", "")), "add <crate>");
        assert_eq!(syntax(&("askclaude", "QUESTION", "")), "askclaude (question)");
        assert_eq!(fill_in("NAME --lib"), "(name) --lib");
    }

    #[test]
    fn missing_argument_shows_usage() {
        for cmd in ["new", "/add", "/explain", "remove", "/search", "install", "git", "ask", "/askclaude", "note"] {
            assert!(matches!(parse(cmd), Action::Usage(_)), "{cmd}");
        }
    }

    #[test]
    fn note_adds_a_line() {
        let path = std::env::temp_dir().join(format!("velora-notes-test-{}.md", std::process::id()));
        let _ = std::fs::remove_file(&path);
        append_note(&path, "first").unwrap(); // makes the file
        std::fs::write(&path, std::fs::read_to_string(&path).unwrap() + "no newline at the end").unwrap();
        append_note(&path, "second").unwrap(); // goes on its own line
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "- first\nno newline at the end\n- second\n");
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn other_lines_run_in_the_shell() {
        assert_eq!(parse("  dir  "), Action::Shell("dir".into()));
        assert_eq!(parse("echo hi"), Action::Shell("echo hi".into()));
        assert_eq!(parse("/nope"), Action::Unknown("/nope".into()));
    }

    #[test]
    fn cd_goes_to_the_right_folder() {
        assert_eq!(parse("cd \"my folder\""), Action::Cd("my folder".into()));
        assert_eq!(parse("cd"), Action::Cd(String::new()));
        assert_eq!(cd_target(""), home());
        assert_eq!(cd_target("~"), home());
        assert_eq!(cd_target("~/code"), home().join("code"));
        assert_eq!(cd_target(".."), PathBuf::from(".."));
        for dir in ["$HOME\\Downloads", "$env:userprofile/Downloads", "%USERPROFILE%\\Downloads", "/d \"%USERPROFILE%\\Downloads", "Downloads"] {
            assert_eq!(cd_target(dir), home().join("Downloads"), "{dir}");
        }
        assert_eq!(cd_target("$HOMEWORK"), PathBuf::from("$HOMEWORK"));
        assert_eq!(cd_target("日本語日本語"), PathBuf::from("日本語日本語"));
    }

    #[test]
    fn claude_opens_in_a_project_folder_not_home() {
        if !WINDOWS {
            let home = Path::new("/home/you");
            assert_eq!(claude_folder(home, home), home.join("rust-practice"));
            assert_eq!(claude_folder(Path::new("/"), home), home.join("rust-practice"));
            assert_eq!(claude_folder(Path::new("/home/you/hello"), home), Path::new("/home/you/hello"));
            return;
        }
        let home = Path::new(r"C:\Users\you");
        let practice = home.join("rust-practice");
        assert_eq!(claude_folder(home, home), practice);
        assert_eq!(claude_folder(Path::new(r"c:\users\YOU"), home), practice); // other spelling, same folder
        assert_eq!(claude_folder(Path::new(r"C:\Users"), home), practice); // above home
        assert_eq!(claude_folder(Path::new(r"D:\"), home), practice); // a drive root
        let project = Path::new(r"C:\Users\you\rust-practice\hello");
        assert_eq!(claude_folder(project, home), project);
    }

    #[test]
    fn hook_settings_json_is_escaped() {
        let json = hook_settings(r"C:\My Apps\ferris.exe");
        assert_eq!(
            json,
            r#"{"hooks":{"UserPromptSubmit":[{"hooks":[{"type":"command","command":"\"C:\\My Apps\\ferris.exe\" --rust-hook"}]}]},"statusLine":{"type":"command","command":"\"C:\\My Apps\\ferris.exe\" --statusline"}}"#
        );
    }

    #[test]
    fn spots_rust_prompt() {
        assert!(prompt_is_rust(r#"{"session_id":"x","prompt":"/rust"}"#));
        assert!(prompt_is_rust(r#"{"prompt": "/rust", "cwd":"C:\\"}"#));
        assert!(prompt_is_rust(r#"{"prompt":"rust"}"#));
        assert!(prompt_is_rust(r#"{"prompt":"/velora"}"#));
        assert!(prompt_is_rust(r#"{"prompt":"rusty"}"#)); // the old name still works
        assert!(prompt_is_rust(r#"{"prompt":"  rust\n"}"#));
        assert!(!prompt_is_rust(r#"{"prompt":"/rustacean"}"#));
        assert!(!prompt_is_rust(r#"{"prompt":"rustacean"}"#));
        assert!(!prompt_is_rust(r#"{"prompt":"how do I learn rust"}"#));
        assert!(!prompt_is_rust(r#"{"cwd":"rust"}"#));
    }

    #[test]
    fn a_click_runs_a_command_or_types_it() {
        let rust = clickable(Mode::Rust);
        let run = |text: &str| Some(Click::Run(text.into()));
        let typed = |text: &str| Some(Click::Command(text.into()));
        assert_eq!(click_on("cargo run", &rust, false), run("cargo run"));
        assert_eq!(click_on("theme", &rust, false), run("theme"));
        assert_eq!(click_on("add", &rust, false), typed("add "));
        assert_eq!(click_on("cargo publish", &rust, false), typed("cargo publish"));
        // Yours runs again with its own words; one from an answer waits for your Enter.
        assert_eq!(click_on("add rand", &rust, true), run("add rand"));
        assert_eq!(click_on("cargo add rand", &rust, false), typed("cargo add rand"));
        assert_eq!(click_on("git push", &rust, true), typed("git push"));
        assert_eq!(click_on("cargo publish --dry-run", &rust, true), typed("cargo publish --dry-run"));
        for other in ["Remove-Item x", "running", ""] {
            assert_eq!(click_on(other, &rust, true), None);
        }
        assert_eq!(click_on("for", &clickable(Mode::Python), true), None); // Python's own word

        let names = |found: Vec<(String, Click)>| found.into_iter().map(|(_, click)| click).collect::<Vec<_>>();
        assert_eq!(names(clicks_in_help("  build  release    build it, or run it", &rust)), [Click::Run("build".into()), Click::Run("release".into())]);
        assert_eq!(names(clicks_in_help(&fill_in("  add CRATE         add one            remove CRATE     take one out"), &rust)), [Click::Command("add ".into()), Click::Command("remove ".into())]);
        assert_eq!(names(clicks_in_answer("Type `cargo run`, not `Vec` or run or `exit`.", false, &rust)), [Click::Run("cargo run".into())]);
        assert_eq!(names(clicks_in_answer("  cargo build", true, &rust)), [Click::Run("cargo build".into())]);
    }
}
