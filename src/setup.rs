//! Setup and uninstall, like a normal Windows app: `velora --setup` makes the shortcuts
//! and adds Velora to Windows "Installed apps"; uninstalling it there opens `--uninstall`.

use std::io::{self, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};

use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui::layout::Rect;
use ratatui::style::{Color, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::commands::{data_dir, home};
use crate::os::{MAC, WINDOWS};
use crate::ui::{ACCENT, BLUE, ERROR, TEXT};

const DIM: Color = Color::Rgb(136, 136, 136);
const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Velora";

/// Where Velora is installed: with cargo's programs if it was installed with cargo (how Crumbs
/// builds it), otherwise in the user's Programs folder (from Velora-Setup.exe), or ~/.local/bin on Linux and macOS.
pub(crate) fn exe() -> PathBuf {
    let cargo = home().join(".cargo").join("bin").join(if WINDOWS { "velora.exe" } else { "velora" });
    if cargo.exists() { cargo } else if !WINDOWS { home().join(".local/bin/velora") } else { local_app_data().join("Programs").join("Velora Terminal").join("velora.exe") }
}

/// Is this program the installed copy? If not (say, a Setup.exe in Downloads), it should set up.
pub(crate) fn is_installed_copy() -> bool {
    let here = std::env::current_exe().and_then(std::fs::canonicalize);
    let installed = std::fs::canonicalize(exe());
    matches!((here, installed), (Ok(a), Ok(b)) if a == b)
}

/// Velora was called Rusty Terminal before 2.0. These are the places the old name used.
fn rusty_programs() -> [PathBuf; 2] {
    [home().join(".cargo").join("bin"), local_app_data().join("Programs").join("Rusty Terminal")]
}

/// Did the old Rusty Terminal just update itself to this? Then this program still has the old name.
pub(crate) fn was_rusty() -> bool {
    std::env::current_exe().is_ok_and(|exe| {
        exe.file_name().is_some_and(|name| name == "rusty-terminal.exe") && rusty_programs().iter().any(|dir| exe.parent() == Some(dir))
    })
}

/// Moves someone from Rusty Terminal to Velora: their settings and chat, and the program itself.
pub(crate) fn move_from_rusty() {
    let old = home().join(".rusty-terminal");
    if old.exists() {
        let _ = std::fs::create_dir_all(data_dir());
        let _ = std::fs::remove_dir_all(old.join("icons")); // the old logo; Velora makes its own
        for entry in std::fs::read_dir(&old).into_iter().flatten().flatten() {
            let new = data_dir().join(entry.file_name());
            if !new.exists() {
                let _ = std::fs::rename(entry.path(), new);
            }
        }
        let _ = std::fs::remove_dir(old); // only goes when it is empty
    }
    if was_rusty() && !exe().exists() {
        let _ = copy_self();
    }
}

/// Removes what the old name left behind, once Velora is installed. A program that is still
/// open can't be removed; that is tried again the next time Velora starts.
pub(crate) fn remove_rusty() {
    if !WINDOWS || !exe().exists() {
        return;
    }
    for shortcut in desktop_shortcuts().into_iter().chain([start_menu_shortcut()]) {
        let _ = std::fs::remove_file(shortcut.with_file_name("Rusty Terminal.lnk"));
    }
    let _ = std::fs::remove_dir_all(profile_folder().with_file_name("RustyTerminal"));
    let _ = Command::new("reg")
        .args(["delete", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\RustyTerminal", "/f"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    for dir in rusty_programs() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("rusty-terminal.") && name.ends_with(".exe") {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    let _ = std::fs::remove_dir(&rusty_programs()[1]); // only goes when it is empty
}

/// Copies this program to where Velora is installed (the old copy is moved aside, as it may be running).
fn copy_self() -> io::Result<PathBuf> {
    let target = exe();
    if !is_installed_copy() {
        if let Some(dir) = target.parent() {
            std::fs::create_dir_all(dir)?;
        }
        if target.exists() {
            let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            if WINDOWS {
                let _ = std::fs::rename(&target, target.with_file_name(format!("velora.old-{stamp}.exe")));
            } else {
                let _ = std::fs::remove_file(&target); // fine here, even while it runs
            }
        }
        std::fs::copy(std::env::current_exe()?, &target)?;
    }
    Ok(target)
}

/// What opens Velora without typing: an entry in Linux's apps menu, or a file on the Mac's Desktop.
pub(crate) fn launcher() -> PathBuf {
    if MAC {
        return crate::commands::desktop().join("Velora Terminal.command");
    }
    let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|dir| dir.is_absolute()).unwrap_or_else(|| home().join(".local/share"));
    data.join("applications").join("velora-terminal.desktop")
}

fn local_app_data() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| home().join("AppData").join("Local"))
}

fn start_menu_shortcut() -> PathBuf {
    let roaming = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| home().join("AppData").join("Roaming"));
    roaming.join(r"Microsoft\Windows\Start Menu\Programs\Velora Terminal.lnk")
}

/// The desktop is in OneDrive on many computers, so look in both places.
fn desktop_shortcuts() -> Vec<PathBuf> {
    ["OneDrive\\Desktop", "Desktop"].iter().map(|dir| home().join(dir).join("Velora Terminal.lnk")).collect()
}

fn profile_folder() -> PathBuf {
    local_app_data().join(r"Microsoft\Windows Terminal\Fragments\Velora")
}

fn reg_add(name: &str, kind: &str, data: &str) -> bool {
    Command::new("reg")
        .args(["add", KEY, "/v", name, "/t", kind, "/d", data, "/f"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// Adds Velora to Windows "Installed apps", with an Uninstall button that opens the uninstall page.
pub(crate) fn register(icon: &str) -> bool {
    let wt = local_app_data().join(r"Microsoft\WindowsApps\wt.exe");
    let uninstall = format!("\"{}\" -p \"Velora Terminal\" \"{}\" --uninstall", wt.display(), exe().display());
    let bin = exe().parent().map(|dir| dir.display().to_string()).unwrap_or_default();
    [
        ("DisplayName", "REG_SZ", "Velora Terminal"),
        ("DisplayVersion", "REG_SZ", env!("CARGO_PKG_VERSION")),
        ("Publisher", "REG_SZ", "Velora Terminal"),
        ("DisplayIcon", "REG_SZ", icon),
        ("InstallLocation", "REG_SZ", &bin),
        ("UninstallString", "REG_SZ", &uninstall),
        ("NoModify", "REG_DWORD", "1"),
        ("NoRepair", "REG_DWORD", "1"),
    ]
    .iter()
    .all(|(name, kind, data)| reg_add(name, kind, data))
}

/// The Installed apps entry shows the icon in the current theme's colours too.
#[cfg(windows)]
pub(crate) fn set_display_icon(icon: &str) {
    let registered = Command::new("reg").args(["query", KEY]).stdout(Stdio::null()).stderr(Stdio::null()).status();
    if registered.is_ok_and(|status| status.success()) {
        reg_add("DisplayIcon", "REG_SZ", icon);
    }
}

/// Makes everything quietly: the icon, shortcuts, Windows Terminal profile and Installed apps entry.
pub(crate) fn install(theme: &str, wait: bool) -> bool {
    let icon = crate::logo::update_icons(theme, wait);
    !WINDOWS || register(&icon.display().to_string())
}

/// What was found on this computer: (found, name, details).
fn found() -> Vec<(bool, &'static str, String)> {
    let rust = Command::new("rustc").arg("--version").output().ok().filter(|out| out.status.success());
    let mut found = vec![
        match rust {
            Some(out) => (true, "Rust", String::from_utf8_lossy(&out.stdout).trim().to_string()),
            None => (false, "Rust", "not found: install it from rustup.rs, then run setup again".into()),
        },
        match crate::python::version() {
            Some(version) => (true, "Python", version.to_string()),
            None => (false, "Python", "not found (only for python mode): get it from python.org/downloads".into()),
        },
        {
            let (here, not): (Vec<_>, Vec<_>) = crate::languages::ALL.iter().partition(|language| language.version().is_some());
            let names = |list: Vec<&crate::languages::Language>| list.iter().map(|language| language.name).collect::<Vec<_>>().join(", ");
            let missing = if not.is_empty() { String::new() } else { format!("not found (only for their own modes): {}", names(not)) };
            (!here.is_empty(), "More languages", [names(here), missing].into_iter().filter(|text| !text.is_empty()).collect::<Vec<_>>().join("; "))
        },
        if crate::commands::claude_installed() {
            (true, "Claude Code", "ask, why and Ask Claude will help you (needs Claude Pro or Max)".into())
        } else {
            (false, "Claude Code", "not found: with Claude Pro, install it and Velora can help you with Rust".into())
        },
        if crate::os::claude_app() { (true, "Claude app", "without a paid plan, your questions open there (Haiku and Sonnet)".into()) } else { (false, "Claude app", "not installed (optional)".into()) },
    ];
    if crate::codex::program().is_some() {
        found.push((true, "Codex", "sign in to it and you get codex mode and the ChatGPT models".into()));
    }
    found
}

fn check(ok: bool, name: &str, detail: &str) -> Line<'static> {
    Line::from(vec![
        Span::from(if ok { "  ✓ " } else { "  x " }).fg(if ok { BLUE } else { ERROR }),
        Span::from(format!("{name:<16}")).fg(TEXT),
        Span::from(detail.to_string()).fg(DIM),
    ])
}

/// A page's text: the title and version right of the logo (`columns` wide), then `lines`.
pub(crate) fn draw_page(frame: &mut ratatui::Frame, columns: u16, title: &str, lines: &[Line<'static>]) {
    let area = frame.area();
    let head = vec![
        Line::from(vec![Span::from(title.to_string()).fg(TEXT).bold(), Span::from(concat!(" v", env!("CARGO_PKG_VERSION"))).fg(DIM)]),
        Line::from("A terminal made for learning Rust.").fg(DIM),
    ];
    frame.render_widget(Paragraph::new(head), Rect { x: columns, y: 1, width: area.width.saturating_sub(columns), height: 2 });
    frame.render_widget(Paragraph::new(lines.to_vec()), Rect { y: 4, height: area.height.saturating_sub(4), ..area });
}

/// Shows a page: the logo and a title in the corner, then `lines`. Returns the key that closed it.
pub(crate) fn page(theme: &str, title: &str, lines: &[Line<'static>], keys: &[KeyCode]) -> io::Result<KeyCode> {
    let mut terminal = ratatui::init();
    let (width, height) = crate::cell_pixels().unwrap_or((10, 20));
    let size = 3 * height as usize;
    let columns = size.div_ceil(width as usize) as u16 + 1;
    let picture = crate::logo::picture(&crate::logo::pixels(theme, size), size, columns - 1);
    let mut drawn = false;
    let key = loop {
        terminal.draw(|frame| {
            draw_page(frame, columns, title, lines);
            crate::ui::fit_colours(frame);
        })?;
        if !drawn {
            let mut out = io::stdout();
            ratatui::crossterm::execute!(out, ratatui::crossterm::cursor::MoveTo(0, 0))?;
            out.write_all(picture.as_bytes())?;
            out.flush()?;
            drawn = true;
        }
        match event::read()? {
            Event::Key(key) if key.kind == KeyEventKind::Press && keys.contains(&key.code) => break key.code,
            Event::Resize(..) => drawn = false,
            _ => {}
        }
    };
    ratatui::restore();
    Ok(key)
}

/// The theme you picked. (The default one was called claude before 2.1.4.)
pub(crate) fn theme() -> String {
    let saved = std::fs::read_to_string(data_dir().join("theme.txt")).unwrap_or_default();
    match saved.trim() {
        "" | "claude" => "default".into(),
        theme => theme.into(),
    }
}

/// `velora --setup`: makes everything, shows what was found, then opens Velora on Enter.
pub(crate) fn setup() -> io::Result<bool> {
    move_from_rusty();
    let theme = theme();
    let copied = copy_self();
    let projects = home().join("rust-practice");
    let _ = std::fs::create_dir_all(&projects); // where your Rust projects go
    let registered = install(&theme, true);
    let desktop = desktop_shortcuts().iter().any(|path| path.exists());
    let mut lines = vec![
        Line::from("  Set up:").fg(ACCENT).bold(),
        match &copied {
            Ok(path) => check(true, "Program", &format!("installed in {}", path.parent().unwrap_or(path).display())),
            Err(e) => check(false, "Program", &format!("could not be copied: {e}")),
        },
        check(projects.exists(), "Projects", &format!("your Rust projects go in {}", projects.display())),
    ];
    if WINDOWS {
        lines.extend([
        check(true, "Icon", "in your theme's colours (it changes when you change the theme)"),
        check(desktop, "Desktop", "shortcut \"Velora Terminal\" with its logo"),
        check(start_menu_shortcut().exists(), "Start menu", "search for Velora Terminal"),
        check(profile_folder().join("velora.json").exists(), "Terminal", "Windows Terminal profile, its tab says Velora Terminal"),
        check(registered, "Installed apps", "uninstall Velora from Windows Settings like any app"),
        ]);
    } else {
        let open = if MAC { "double-click \"Velora Terminal\" on your Desktop" } else { "Velora Terminal is in your apps menu" };
        let typed = if crate::os::had_local_bin() { "velora".to_string() } else { exe().display().to_string() };
        lines.extend([
            check(launcher().exists(), "Open it", open),
            check(true, "In a terminal", &format!("type {typed}")),
            check(true, "Uninstall", &format!("type {typed} --uninstall")),
        ]);
    }
    lines.extend([Line::from(""), Line::from("  Found on this computer:").fg(ACCENT).bold()]);
    lines.extend(found().iter().map(|(ok, name, detail)| check(*ok, name, detail)));
    lines.extend([Line::from(""), Line::from("  Enter  open Velora Terminal     Esc  close").fg(DIM)]);
    if page(&theme, "Velora Terminal setup", &lines, &[KeyCode::Enter, KeyCode::Esc])? != KeyCode::Enter {
        return Ok(false);
    }
    if !WINDOWS {
        return Ok(true); // it goes on right here
    }
    // Open the installed Velora in Windows Terminal with its profile; if that fails, run it right here.
    let wt = local_app_data().join(r"Microsoft\WindowsApps\wt.exe");
    let opened = Command::new(wt).arg("-p").arg("Velora Terminal").arg(exe()).spawn();
    Ok(opened.is_err())
}

/// `velora --uninstall` (the Uninstall button in Windows Settings): asks, then removes
/// everything Velora made. Your Rust projects are never touched.
pub(crate) fn uninstall() -> io::Result<()> {
    let theme = theme();
    let mut keep_notes = true;
    loop {
        let notes = if keep_notes { "kept (press D to delete them too)" } else { "deleted too (press D to keep them)" };
        let lines = vec![
            Line::from("  Uninstall Velora Terminal?").fg(ACCENT).bold(),
            Line::from(""),
            Line::from("  This removes:").fg(TEXT),
            Line::from(if WINDOWS { "    • the desktop and Start menu shortcuts" } else if MAC { "    • \"Velora Terminal\" on your Desktop" } else { "    • Velora in your apps menu" }).fg(DIM),
            Line::from(if WINDOWS { "    • the Windows Terminal profile, and the Installed apps entry" } else { "    • its icon" }).fg(DIM),
            Line::from("    • Velora Terminal itself").fg(DIM),
            Line::from(format!("    • your Velora settings, chat and notes: {notes}")).fg(DIM),
            Line::from(""),
            Line::from(format!("  Your Rust projects in {} are not touched.", home().join("rust-practice").display())).fg(BLUE),
            Line::from(""),
            Line::from("  Enter  uninstall     D  keep or delete notes     Esc  cancel").fg(DIM),
        ];
        match page(&theme, "Velora Terminal", &lines, &[KeyCode::Enter, KeyCode::Esc, KeyCode::Char('d'), KeyCode::Char('D')])? {
            KeyCode::Enter => break,
            KeyCode::Esc => return Ok(()),
            _ => keep_notes = !keep_notes,
        }
    }

    let mut done = Vec::new();
    if !WINDOWS {
        done.push(check(std::fs::remove_file(launcher()).is_ok() || !launcher().exists(), "Launcher", &launcher().display().to_string()));
        done.push(check(std::fs::remove_file(exe()).is_ok(), "Program", &exe().display().to_string()));
    }
    if WINDOWS {
        for shortcut in desktop_shortcuts().into_iter().chain([start_menu_shortcut()]) {
            if shortcut.exists() {
                done.push(check(std::fs::remove_file(&shortcut).is_ok(), "Shortcut", &shortcut.display().to_string()));
            }
        }
        done.push(check(std::fs::remove_dir_all(profile_folder()).is_ok() || !profile_folder().exists(), "Terminal", "profile removed"));
        let unregistered = Command::new("reg").args(["delete", KEY, "/f"]).stdout(Stdio::null()).stderr(Stdio::null()).status();
        done.push(check(unregistered.is_ok_and(|status| status.success()), "Installed apps", "entry removed"));
    }
    if keep_notes {
        done.push(check(true, "Notes", &format!("kept in {}", data_dir().display())));
    } else {
        done.push(check(std::fs::remove_dir_all(data_dir()).is_ok(), "Notes", "settings, chat and notes deleted"));
    }
    if WINDOWS {
        done.push(check(true, "Program", "is removed as soon as this window closes"));
    }
    let mut lines = vec![Line::from("  Velora Terminal is uninstalled. Bye, and keep learning Rust!").fg(ACCENT).bold(), Line::from("")];
    lines.extend(done);
    lines.extend([Line::from(""), Line::from("  Press Enter to close.").fg(DIM)]);
    page(&theme, "Velora Terminal", &lines, &[KeyCode::Enter, KeyCode::Esc])?;

    if !WINDOWS {
        return Ok(());
    }
    // A running program can't delete itself, so a helper waits a moment and then removes it.
    let dir = exe().parent().map(|dir| dir.display().to_string()).unwrap_or_default();
    let script = if dir.ends_with("Velora Terminal") {
        format!("timeout /t 2 /nobreak >nul & rmdir /s /q \"{dir}\"") // its own folder in Programs
    } else {
        format!("timeout /t 2 /nobreak >nul & cargo uninstall velora >nul 2>&1 & del /f /q \"{}\" \"{dir}\\velora.old*.exe\" >nul 2>&1", exe().display())
    };
    let _ = Command::new("cmd").args(["/c", &script]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    Ok(())
}
