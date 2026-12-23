//! What is different on Windows, Linux and macOS, in one place. The rest of Velora asks this file.
//! `cfg!(windows)` is a true or false that the compiler fills in, so each system gets its own answers.

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

pub(crate) const WINDOWS: bool = cfg!(windows);
pub(crate) const MAC: bool = cfg!(target_os = "macos");

pub(crate) const NAME: &str = if WINDOWS { "Windows" } else if MAC { "macOS" } else { "Linux" };

/// What runs the commands Velora doesn't know itself.
pub(crate) const SHELL: &str = if WINDOWS { "PowerShell" } else { "the shell (sh)" };
/// The program that shows your files.
pub(crate) const FILES: &str = if WINDOWS { "File Explorer" } else if MAC { "Finder" } else { "your file manager" };
/// curl, and the place where output disappears.
pub(crate) const CURL: &str = if WINDOWS { "curl.exe" } else { "curl" };
pub(crate) const NOWHERE: &str = if WINDOWS { "NUL" } else { "/dev/null" };

/// Your home folder: C:\Users\you, /home/you or /Users/you.
pub(crate) fn home() -> PathBuf {
    PathBuf::from(std::env::var(if WINDOWS { "USERPROFILE" } else { "HOME" }).unwrap_or_else(|_| ".".into()))
}

/// Was ~/.local/bin on the PATH already? (Then typing velora in any terminal works.)
static HAD_LOCAL_BIN: OnceLock<bool> = OnceLock::new();

pub(crate) fn had_local_bin() -> bool {
    *HAD_LOCAL_BIN.get().unwrap_or(&true)
}

/// Opened from a menu, Linux and macOS programs don't get your terminal's whole PATH: cargo and claude
/// would be missing. This adds the places they live in. Call it before any thread starts.
pub(crate) fn add_usual_folders() {
    if WINDOWS {
        return;
    }
    let mut path: Vec<PathBuf> = std::env::var_os("PATH").map(|path| std::env::split_paths(&path).collect()).unwrap_or_default();
    let local = home().join(".local/bin");
    let _ = HAD_LOCAL_BIN.set(path.contains(&local));
    for folder in [home().join(".cargo/bin"), local, "/opt/homebrew/bin".into(), "/usr/local/bin".into()] {
        if !path.contains(&folder) {
            path.push(folder);
        }
    }
    if let Ok(path) = std::env::join_paths(path) {
        // SAFETY: no other threads exist yet, so nothing else can read the environment at the same time.
        unsafe { std::env::set_var("PATH", path) };
    }
}

/// Where a program is, if it's on the PATH: find("claude") looks for claude.exe and claude.cmd on Windows.
pub(crate) fn find(program: &str) -> Option<PathBuf> {
    let endings: &[&str] = if WINDOWS { &[".exe", ".cmd"] } else { &[""] };
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).flat_map(|folder| endings.iter().map(move |end| folder.join(format!("{program}{end}")))).find(|file| file.is_file())
}

/// Where Claude's installer puts it, which isn't always on the PATH.
pub(crate) fn claude() -> PathBuf {
    home().join(".local").join("bin").join(if WINDOWS { "claude.exe" } else { "claude" })
}

/// Is the Claude desktop app here?
pub(crate) fn claude_app() -> bool {
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_default();
    let packages = std::fs::read_dir(local.join("Packages")).into_iter().flatten().flatten();
    Path::new("/Applications/Claude.app").exists() || local.join(r"AnthropicClaude\claude.exe").exists()
        || packages.into_iter().any(|entry| entry.file_name().to_string_lossy().to_lowercase().contains("claude"))
}

/// A command line, ready to start: PowerShell on Windows, sh everywhere else.
pub(crate) fn shell(line: &str) -> Command {
    let mut shell = Command::new(if WINDOWS { "powershell" } else { "sh" });
    shell.args(if WINDOWS { &["-NoProfile", "-Command"][..] } else { &["-c"] }).arg(line);
    shell
}

/// 'text' for that shell. A ' inside is '' in PowerShell, and '\'' in sh.
pub(crate) fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', if WINDOWS { "''" } else { r"'\''" }))
}

/// Gives a program its own session on Linux and macOS: stop_all can then end everything it started, and a
/// password question (sudo) fails with a clear message instead of taking over Velora's keyboard.
pub(crate) fn own_session(command: &mut Command) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        unsafe extern "C" {
            fn setsid() -> i32;
        }
        // SAFETY: setsid is one of the few things that is allowed between fork and exec.
        unsafe {
            command.pre_exec(|| {
                setsid();
                Ok(())
            })
        };
    }
    let _ = command;
}

/// Gives a program its own console without a window, so what it changes there stays there.
pub(crate) fn own_console(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let _ = command;
}

/// Ends a program and everything it started (cargo, your program), not only the shell itself.
pub(crate) fn stop_all(id: u32) {
    let mut stop = Command::new(if WINDOWS { "taskkill" } else { "kill" });
    if WINDOWS {
        stop.args(["/T", "/F", "/PID", &id.to_string()]);
    } else {
        stop.args(["-KILL", "--", &format!("-{id}")]); // -id: the whole session's group
    }
    let _ = quiet(&mut stop).status();
}

/// Without input, and with nothing of it on Velora's screen.
fn quiet(command: &mut Command) -> &mut Command {
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
}

/// Opens a web page in your usual browser.
pub(crate) fn open_link(link: &str) -> io::Result<()> {
    let mut open = Command::new(if WINDOWS { "rundll32" } else if MAC { "open" } else { "xdg-open" });
    if WINDOWS {
        open.arg("url.dll,FileProtocolHandler");
    }
    quiet(open.arg(link)).spawn().map(|_| ())
}

/// Opens a folder, or shows where a file is. It never starts the file.
#[cfg(windows)]
pub(crate) fn show(path: &Path) -> io::Result<()> {
    use std::os::windows::process::CommandExt; // raw_arg: explorer needs /select,"path" exactly
    let select = if path.is_dir() { "" } else { "/select," };
    Command::new("explorer").raw_arg(format!("{select}\"{}\"", path.display())).spawn().map(|_| ())
}

#[cfg(not(windows))]
pub(crate) fn show(path: &Path) -> io::Result<()> {
    let folder = if path.is_dir() { path } else { path.parent().unwrap_or(path) };
    let mut open = Command::new(if MAC { "open" } else { "xdg-open" });
    if MAC && !path.is_dir() {
        open.arg("-R").arg(path); // Finder can point at the file itself
    } else {
        open.arg(folder);
    }
    quiet(&mut open).spawn().map(|_| ())
}

/// Opens a text file in the system's own editor (Notepad, TextEdit…), in its own window.
pub(crate) fn edit(file: &Path) -> io::Result<()> {
    let mut editor = Command::new(if WINDOWS { "notepad.exe" } else if MAC { "open" } else { "xdg-open" });
    if MAC {
        editor.arg("-t"); // as text
    }
    quiet(editor.arg(file)).spawn().map(|_| ())
}

/// Can this terminal show pictures (sixel)? Windows Terminal can; elsewhere only some, known by name.
pub(crate) fn shows_pictures() -> bool {
    let var = |name: &str| std::env::var(name).unwrap_or_default();
    WINDOWS
        || (var("TMUX").is_empty()
            && (["iTerm.app", "WezTerm"].contains(&var("TERM_PROGRAM").as_str())
                || ["foot", "mlterm", "contour"].iter().any(|name| var("TERM").starts_with(name))
                || var("KONSOLE_VERSION").parse::<u32>().is_ok_and(|version| version >= 220400)
                || !var("WT_SESSION").is_empty())) // Linux inside Windows Terminal
}

/// The Mac's own Terminal had only 256 colours for years, and shows other ones wrong.
pub(crate) fn few_colours() -> bool {
    MAC && std::env::var("TERM_PROGRAM").is_ok_and(|name| name == "Apple_Terminal") && std::env::var_os("COLORTERM").is_none()
}

/// The nearest of those 256: a 6 x 6 x 6 cube of colours, and 24 grays.
pub(crate) fn nearest_colour([r, g, b]: [u8; 3]) -> u8 {
    const STEPS: [i32; 6] = [0, 95, 135, 175, 215, 255];
    let far = |c: [i32; 3]| (c[0] - r as i32).pow(2) + (c[1] - g as i32).pow(2) + (c[2] - b as i32).pow(2);
    let step = |c: u8| (0..6).min_by_key(|&i| (STEPS[i] - c as i32).abs()).unwrap_or(0);
    let (x, y, z) = (step(r), step(g), step(b));
    let gray = (0..24).min_by_key(|i| far([8 + 10 * i; 3])).unwrap_or(0);
    if far([8 + 10 * gray; 3]) < far([STEPS[x], STEPS[y], STEPS[z]]) { 232 + gray as u8 } else { (16 + 36 * x + 6 * y + z) as u8 }
}

/// How the keyboard is set up right now, to put it back after Claude or Codex changed it.
#[cfg(windows)]
pub(crate) fn keyboard_mode() -> Option<u32> {
    let handle = crossterm_winapi::Handle::current_in_handle().ok()?;
    crossterm_winapi::ConsoleMode::from(handle).mode().ok()
}

#[cfg(windows)]
pub(crate) fn set_keyboard_mode(mode: Option<u32>) {
    if let (Some(mode), Ok(handle)) = (mode, crossterm_winapi::Handle::current_in_handle()) {
        let _ = crossterm_winapi::ConsoleMode::from(handle).set_mode(mode);
    }
}

#[cfg(not(windows))]
pub(crate) fn keyboard_mode() -> Option<String> {
    let out = Command::new("stty").arg("-g").stdin(Stdio::inherit()).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

#[cfg(not(windows))]
pub(crate) fn set_keyboard_mode(mode: Option<String>) {
    if let Some(mode) = mode {
        let _ = Command::new("stty").arg(mode).stdin(Stdio::inherit()).status();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quoted_text_stays_one_text() {
        let text = "it's $HOME; echo \"no\"";
        let line = if WINDOWS { format!("Write-Output {}", quoted(text)) } else { format!("printf %s {}", quoted(text)) };
        let out = shell(&line).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim_end(), text);
    }

    #[test]
    fn finds_programs_and_near_colours() {
        assert!(find("cargo").is_some());
        assert!(find("no-such-program-here").is_none());
        assert_eq!(nearest_colour([255, 0, 0]), 196);
        assert_eq!(nearest_colour([0, 0, 0]), 16);
        assert_eq!(nearest_colour([40, 41, 40]), 235);
    }
}
