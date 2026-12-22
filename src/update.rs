//! Updates: Velora asks GitHub for the newest release, says when there is one, and `update` shows a
//! page where you pick Update now or Not now. Updating downloads the new Velora with a percent bar,
//! swaps it in and starts it again. Downloads use curl, which comes with Windows and macOS and is on almost every Linux.

use std::io::{self, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui::layout::Rect;
use ratatui::style::{Color, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Gauge, Paragraph};

use crate::os::{CURL, NOWHERE, WINDOWS};
use crate::ui::{ACCENT, BLUE, ERROR, OUTLINE, TEXT, outline};

/// Where new versions are published (GitHub Releases).
const REPO: &str = "crumbsssssss/velora-terminal";
const DIM: Color = Color::Rgb(136, 136, 136);

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Release {
    pub(crate) version: String, // like "1.7.0"
    notes: Vec<String>,         // what's new, from the release's description
    url: String,                // where the new Velora downloads from
    size: u64,                  // its size in bytes, for the percent bar
    history: Vec<(String, Vec<String>)>, // the changelog: every version and what was new in it, newest first
}

/// A release the background check found, until main shows it.
static FOUND: Mutex<Option<Release>> = Mutex::new(None);
/// Set after an update to the new program: when Velora closes, main starts it.
static RESTART: Mutex<Option<PathBuf>> = Mutex::new(None);

/// "1.10.2" -> [1, 10, 2], so 1.10 counts as newer than 1.9 (comparing text would say no).
fn numbers(version: &str) -> Vec<u32> {
    version.trim_start_matches('v').split('.').map(|part| part.parse().unwrap_or(0)).collect()
}

pub(crate) fn is_newer(version: &str) -> bool {
    numbers(version) > numbers(env!("CARGO_PKG_VERSION"))
}

/// A release's description as short lines, without the "- " and "**bold**" marks GitHub uses.
fn notes(body: &str) -> Vec<String> {
    body.lines()
        .map(|line| line.trim().trim_start_matches("- ").replace("**", "").replace('`', "").trim().to_string())
        .filter(|line| !line.is_empty() && !line.starts_with("Already have"))
        .collect()
}

/// Is this the download for this computer? The setup .exe on Windows, else e.g. velora-linux-x86_64.tar.gz.
fn is_ours(name: &str) -> bool {
    // A Mac calls its own chip arm64, everyone else aarch64. The names are what `uname -m` says there.
    let chip = if crate::os::MAC { std::env::consts::ARCH.replace("aarch64", "arm64") } else { std::env::consts::ARCH.into() };
    if WINDOWS { name.ends_with(".exe") } else { name == format!("velora-{}-{chip}.tar.gz", crate::os::NAME.to_lowercase()) }
}

/// Reads GitHub's answer: the releases, newest first.
fn parse(json: &str) -> Option<Release> {
    let json: serde_json::Value = serde_json::from_str(json).ok()?;
    let releases: Vec<&serde_json::Value> = json.as_array()?.iter().filter(|r| r["draft"] != true && r["prerelease"] != true).collect();
    let version = |release: &serde_json::Value| Some(release["tag_name"].as_str()?.trim_start_matches('v').to_string());
    let newest = releases.iter().max_by_key(|release| numbers(release["tag_name"].as_str().unwrap_or("")))?;
    Some(Release {
        history: releases.iter().filter_map(|release| Some((version(release)?, notes(release["body"].as_str().unwrap_or(""))))).collect(),
        ..one(newest)?
    })
}

/// One release from GitHub's answer. None when it has no download for this computer.
fn one(release: &serde_json::Value) -> Option<Release> {
    let asset = release["assets"].as_array()?.iter().find(|asset| asset["name"].as_str().is_some_and(is_ours))?;
    Some(Release {
        version: release["tag_name"].as_str()?.trim_start_matches('v').to_string(),
        notes: notes(release["body"].as_str().unwrap_or("")).into_iter().take(6).collect(),
        url: asset["browser_download_url"].as_str()?.to_string(),
        size: asset["size"].as_u64()?,
        history: Vec::new(),
    })
}

/// The releases older than `than` you can go back to, newest first. Before 2.0 it was Rusty Terminal, another program.
fn older(json: &str, than: &str) -> Vec<Release> {
    let json: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    let mut found: Vec<Release> = json.as_array().into_iter().flatten().filter(|r| r["draft"] != true && r["prerelease"] != true).filter_map(one).collect();
    found.retain(|release| numbers(&release.version) < numbers(than) && numbers(&release.version) >= vec![2]);
    found.sort_by_key(|release| std::cmp::Reverse(numbers(&release.version)));
    found
}

/// Asks GitHub for the newest release. Err says why it couldn't.
pub(crate) fn latest() -> Result<Release, String> {
    parse(&releases()?).ok_or_else(|| "GitHub's answer had no Velora download".into())
}

/// The older versions `downgrade` can put back: all of them, or only the one you typed.
pub(crate) fn older_versions(wanted: &str) -> Result<Vec<Release>, String> {
    let mut found = older(&releases()?, env!("CARGO_PKG_VERSION"));
    if found.is_empty() {
        return Err("there is no older Velora for this computer yet".into());
    }
    let wanted = wanted.trim_start_matches('v');
    if !wanted.is_empty() {
        let all: Vec<String> = found.iter().map(|release| release.version.clone()).collect();
        found.retain(|release| release.version == wanted);
        if found.is_empty() {
            return Err(format!("{wanted} isn't one of the older versions. You can pick {}", all.join(", ")));
        }
    }
    Ok(found)
}

/// GitHub's list of releases, as it sends it.
fn releases() -> Result<String, String> {
    let out = Command::new(CURL)
        .args(["-s", "-f", "-L", "--max-time", "10", "-H", "User-Agent: velora"])
        .arg(format!("https://api.github.com/repos/{REPO}/releases?per_page=30"))
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|_| "curl is missing".to_string())?;
    if !out.status.success() {
        return Err("couldn't reach GitHub (no internet, or no release yet)".into());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Which version is the newest, from where github.com/…/releases/latest sends you. GitHub's API (which `latest`
/// asks) allows only 60 questions an hour, and this page isn't part of it: fine to ask every minute.
fn newest_version() -> Option<String> {
    let out = Command::new(CURL)
        .args(["-s", "-I", "-o", NOWHERE, "-w", "%{redirect_url}", "--max-time", "10", "-H", "User-Agent: velora"])
        .arg(format!("https://github.com/{REPO}/releases/latest"))
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    version_in(&String::from_utf8_lossy(&out.stdout))
}

/// "https://github.com/…/releases/tag/v2.1.7" -> "2.1.7"
fn version_in(link: &str) -> Option<String> {
    Some(link.trim().rsplit_once("/tag/v")?.1.to_string())
}

/// Starts the check in the background (so Velora opens at once) and tidies up after an old update.
pub(crate) fn check_in_background() {
    std::thread::spawn(|| {
        // The version an update replaced was kept next to the program; it can go now.
        if let Some(dir) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(PathBuf::from)) {
            for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                if entry.file_name().to_string_lossy().starts_with("velora.updated-") {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
        crate::setup::remove_rusty(); // what the old name, Rusty Terminal, left behind
        // Then once a minute, so a Velora that stays open hears about a new version too. One notice for each version.
        let mut told = env!("CARGO_PKG_VERSION").to_string();
        loop {
            if newest_version().is_some_and(|version| numbers(&version) > numbers(&told))
                && let Ok(release) = latest()
                && numbers(&release.version) > numbers(&told) // GitHub's list can be a minute behind: then the next time
            {
                told = release.version.clone();
                *FOUND.lock().unwrap_or_else(|e| e.into_inner()) = Some(release);
            }
            std::thread::sleep(Duration::from_secs(60));
        }
    });
}

/// A newer release, if the check found one. Gives it only once, so the notice shows once.
pub(crate) fn take_newer() -> Option<Release> {
    FOUND.lock().unwrap_or_else(|e| e.into_inner()).take().filter(|release| is_newer(&release.version))
}

pub(crate) fn restart_wanted() -> Option<PathBuf> {
    RESTART.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// Draws the logo and the title in the corner, like the setup page.
fn header(frame: &mut ratatui::Frame, columns: u16, title: &str) {
    let area = frame.area();
    let head = vec![
        Line::from(vec![Span::from(title.to_string()).fg(TEXT).bold(), Span::from(concat!(" v", env!("CARGO_PKG_VERSION"))).fg(DIM)]),
        Line::from("A terminal made for learning Rust.").fg(DIM),
    ];
    frame.render_widget(Paragraph::new(head), Rect { x: columns, y: 1, width: area.width.saturating_sub(columns), height: 2 });
}

fn draw_logo(picture: &str) -> io::Result<()> {
    let mut out = io::stdout();
    ratatui::crossterm::execute!(out, ratatui::crossterm::cursor::MoveTo(0, 0))?;
    out.write_all(picture.as_bytes())?;
    out.flush()
}

/// The logo as tall as three lines, and the columns it covers with a space after it.
fn logo(theme: &str) -> (String, u16) {
    let (width, height) = crate::cell_pixels().unwrap_or((10, 20));
    let size = 3 * height as usize;
    let columns = size.div_ceil(width as usize) as u16 + 1;
    (crate::logo::picture(&crate::logo::pixels(theme, size), size, columns - 1), columns)
}

fn megabytes(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1_048_576.0)
}

/// The update page. Returns true when Velora was updated (then it should close and start again).
/// The caller has already left Velora's screen, and comes back to it afterwards.
pub(crate) fn run(theme: &str, release: &Release, demo: bool) -> io::Result<bool> {
    let (picture, columns) = logo(theme);
    let mut terminal = ratatui::init();
    let result = pages(&mut terminal, &picture, columns, release, demo);
    ratatui::restore();
    result
}

/// The downgrade page: pick an older version and it replaces this one. Returns true when it did.
/// The caller has already left Velora's screen, and comes back to it afterwards.
pub(crate) fn downgrade(theme: &str, releases: &[Release], demo: bool) -> io::Result<bool> {
    let (picture, columns) = logo(theme);
    let releases = &releases[..releases.len().min(LISTED)];
    let mut terminal = ratatui::init();
    let mut choice = 0;
    let picked = pick(&mut terminal, &picture, columns, "Velora Terminal downgrade", &"123456789"[..releases.len()], &mut choice, |choice| older_list(releases, choice));
    let _ = ratatui::crossterm::execute!(io::stdout(), ratatui::crossterm::event::DisableMouseCapture);
    let result = match picked {
        Ok(Some(i)) => install(&mut terminal, &picture, columns, &releases[i], demo),
        Ok(None) => Ok(false),
        Err(e) => Err(e),
    };
    ratatui::restore();
    result
}

/// How wide the outline of the picked row is.
const ROW: usize = 48;
/// How many versions the downgrade page lists: one for each number key. `downgrade 2.0.3` gets an older one.
const LISTED: usize = 9;

/// The downgrade page's text, and the line its first version is on. Under the list: what the marked version was about.
pub(crate) fn older_list(releases: &[Release], choice: usize) -> (Vec<Line<'static>>, usize) {
    let mut lines = vec![Line::from(concat!("  You have v", env!("CARGO_PKG_VERSION"), ". Go back to:")).fg(TEXT), Line::from("")];
    let first = lines.len();
    for (i, release) in releases.iter().enumerate() {
        let name = format!("{}. v{}", i + 1, release.version);
        lines.push(if i == choice {
            Line::from(vec![Span::from("  › ").fg(BLUE).bold(), Span::from(name).fg(BLUE).bold(), Span::from(format!("  ({} download)", megabytes(release.size))).fg(DIM)])
        } else {
            Line::from(format!("    {name}")).fg(TEXT)
        });
        if i == choice {
            outline(&mut lines, first + i, ROW);
        }
    }
    lines.extend([Line::from(""), Line::from("  Your settings and projects stay. Type update later to get the newest again.").fg(TEXT)]);
    lines.extend([Line::from("  ↑↓ pick   Enter, its number or a click gets it   Esc back").fg(DIM), Line::from("")]);
    if let Some(release) = releases.get(choice).filter(|release| !release.notes.is_empty()) {
        lines.push(Line::from(format!("  What v{} brought:", release.version)).fg(ACCENT).bold());
        lines.extend(release.notes.iter().map(|note| Line::from(format!("    • {note}")).fg(DIM)));
    }
    (lines, first)
}

const OPTIONS: [&str; 3] = ["Update now", "See the changelog", "Not now"];

/// The first page: the new version, what's new in it, and the options.
pub(crate) fn choices(release: &Release, choice: usize) -> Vec<Line<'static>> {
    let mut lines = vec![
        Line::from(vec![
            Span::from("  A new version is out: ").fg(TEXT),
            Span::from(format!("v{}", release.version)).fg(ACCENT).bold(),
            Span::from(format!("  ({} download)", megabytes(release.size))).fg(DIM),
        ]),
        Line::from(""),
    ];
    if !release.notes.is_empty() {
        lines.push(Line::from("  What's new:").fg(ACCENT).bold());
        lines.extend(release.notes.iter().map(|note| Line::from(format!("    • {note}")).fg(DIM)));
        lines.push(Line::from(""));
    }
    for (i, option) in OPTIONS.iter().enumerate() {
        lines.push(if i == choice {
            Line::from(vec![Span::from("  › ").fg(BLUE).bold(), Span::from(*option).fg(BLUE).bold()])
        } else {
            Line::from(format!("    {option}")).fg(TEXT)
        });
        if i == choice {
            let row = lines.len() - 1;
            outline(&mut lines, row, ROW);
        }
    }
    lines.extend([Line::from(""), Line::from("  ↑↓ pick   Enter choose   Y update   C changelog   N or Esc not now").fg(DIM)]);
    lines
}

/// The changelog page: every version on GitHub, newest first, with yours marked.
pub(crate) fn changelog(release: &Release) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    for (version, notes) in &release.history {
        let mark = match numbers(version).cmp(&numbers(env!("CARGO_PKG_VERSION"))) {
            std::cmp::Ordering::Greater => "  new",
            std::cmp::Ordering::Equal => "  you have this one",
            std::cmp::Ordering::Less => "",
        };
        lines.push(Line::from(vec![Span::from(format!("  v{version}")).fg(BLUE).bold(), Span::from(mark).fg(ACCENT)]));
        lines.extend(notes.iter().map(|note| Line::from(format!("    • {note}")).fg(TEXT)));
        lines.push(Line::from(""));
    }
    lines
}

/// Shows the changelog until Esc or Enter; ↑↓, PgUp/PgDn and the wheel scroll it.
fn show_changelog(terminal: &mut ratatui::DefaultTerminal, picture: &str, columns: u16, release: &Release) -> io::Result<()> {
    let text = Paragraph::new(changelog(release)).wrap(ratatui::widgets::Wrap { trim: false });
    let (mut scroll, mut drawn) = (0u16, false);
    loop {
        let mut last = 0; // how far it can scroll
        terminal.draw(|frame| {
            header(frame, columns, "Velora Terminal changelog");
            let area = frame.area();
            let room = Rect { y: 4, height: area.height.saturating_sub(6), ..area };
            last = (text.line_count(room.width) as u16).saturating_sub(room.height);
            scroll = scroll.min(last);
            frame.render_widget(text.clone().scroll((scroll, 0)), room.intersection(area));
            let hint = Rect { y: area.height.saturating_sub(1), height: 1, ..area };
            frame.render_widget(Line::from("  ↑↓ scroll   Esc back").fg(DIM), hint.intersection(area));
            crate::ui::fit_colours(frame);
        })?;
        if !drawn {
            draw_logo(picture)?;
            drawn = true;
        }
        match event::read()? {
            Event::Key(key) if key.kind == KeyEventKind::Press => match key.code {
                KeyCode::Up => scroll = scroll.saturating_sub(1),
                KeyCode::Down => scroll = (scroll + 1).min(last),
                KeyCode::PageUp => scroll = scroll.saturating_sub(10),
                KeyCode::PageDown => scroll = (scroll + 10).min(last),
                KeyCode::Esc | KeyCode::Enter => return Ok(()),
                _ => {}
            },
            Event::Mouse(mouse) => match mouse.kind {
                event::MouseEventKind::ScrollUp => scroll = scroll.saturating_sub(3),
                event::MouseEventKind::ScrollDown => scroll = (scroll + 3).min(last),
                _ => {}
            },
            Event::Resize(..) => drawn = false,
            _ => {}
        }
    }
}

/// Shows a page with options until one is picked: ↑↓ and Enter, its letter, or a click. None: Esc.
/// `page` gives the lines for the option that is marked now, and the line the first option is on.
fn pick(terminal: &mut ratatui::DefaultTerminal, picture: &str, columns: u16, title: &str, letters: &str, choice: &mut usize, page: impl Fn(usize) -> (Vec<Line<'static>>, usize)) -> io::Result<Option<usize>> {
    let options = letters.len();
    let mut drawn = false;
    let _ = ratatui::crossterm::execute!(io::stdout(), ratatui::crossterm::event::EnableMouseCapture);
    loop {
        let (lines, first) = page(*choice);
        terminal.draw(|frame| {
            header(frame, columns, title);
            let area = frame.area();
            frame.render_widget(Paragraph::new(lines), Rect { y: 4, height: area.height.saturating_sub(4), ..area });
            crate::ui::fit_colours(frame);
        })?;
        if !drawn {
            draw_logo(picture)?;
            drawn = true;
        }
        match event::read()? {
            Event::Key(key) if key.kind == KeyEventKind::Press => match key.code {
                KeyCode::Up => *choice = (*choice + options - 1) % options,
                KeyCode::Down | KeyCode::Tab => *choice = (*choice + 1) % options,
                KeyCode::Enter => return Ok(Some(*choice)),
                KeyCode::Esc => return Ok(None),
                KeyCode::Char(c) => {
                    if let Some(i) = letters.find(c.to_ascii_lowercase()) {
                        return Ok(Some(i));
                    }
                }
                _ => {}
            },
            Event::Mouse(mouse) if matches!(mouse.kind, event::MouseEventKind::Down(_)) => {
                if let Some(row) = (mouse.row as usize).checked_sub(4 + first).filter(|row| *row < options + OUTLINE) {
                    // The marked one is three lines high, with its outline.
                    return Ok(Some(if row < *choice { row } else { row.saturating_sub(OUTLINE).max(*choice) }));
                }
            }
            Event::Resize(..) => drawn = false,
            _ => {}
        }
    }
}

/// The systems Velora is for: (name, its part of the README, what to do there).
const SYSTEMS: [(&str, &str, &str); 3] = [
    ("Windows", "windows", "Download Velora-Setup.exe and double-click it."),
    ("Linux", "linux", "One line to paste in a terminal installs it."),
    ("macOS", "macos", "One line to paste in Terminal installs it."),
];

/// The downloads page's text, and the line its first option is on.
pub(crate) fn systems(choice: usize) -> (Vec<Line<'static>>, usize) {
    let mut lines = vec![Line::from("  Got another computer, or a new system on this one? Pick it:").fg(TEXT), Line::from("")];
    let first = lines.len();
    for (i, (name, _, _)) in SYSTEMS.iter().enumerate() {
        let here = if *name == crate::os::NAME { "  you are on this one" } else { "" };
        lines.push(if i == choice {
            Line::from(vec![Span::from("  › ").fg(BLUE).bold(), Span::from(*name).fg(BLUE).bold(), Span::from(here).fg(DIM)])
        } else {
            Line::from(vec![Span::from(format!("    {name}")).fg(TEXT), Span::from(here).fg(DIM)])
        });
        if i == choice {
            outline(&mut lines, first + i, ROW);
        }
    }
    let (_, part, how) = SYSTEMS[choice];
    lines.extend([
        Line::from(""),
        Line::from(format!("  {how}")).fg(TEXT),
        Line::from(format!("  https://github.com/{REPO}#{part}")).fg(DIM),
        Line::from(""),
        Line::from("  ↑↓ pick   Enter or click opens its download page   Esc back").fg(DIM),
    ]);
    (lines, first)
}

/// The downloads page: opens the download of the system you pick in your browser. Gives its name, the link and if that worked.
/// The caller has already left Velora's screen, and comes back to it afterwards.
pub(crate) fn downloads(theme: &str) -> io::Result<Option<(&'static str, String, io::Result<()>)>> {
    let (picture, columns) = logo(theme);
    let mut terminal = ratatui::init();
    let mut choice = SYSTEMS.iter().position(|(name, _, _)| *name == crate::os::NAME).unwrap_or(0);
    let picked = pick(&mut terminal, &picture, columns, "Velora Terminal downloads", "wlm", &mut choice, systems);
    let _ = ratatui::crossterm::execute!(io::stdout(), ratatui::crossterm::event::DisableMouseCapture);
    ratatui::restore();
    Ok(picked?.map(|i| {
        let link = format!("https://github.com/{REPO}#{}", SYSTEMS[i].1);
        let opened = crate::os::open_link(&link);
        (SYSTEMS[i].0, link, opened)
    }))
}

fn pages(terminal: &mut ratatui::DefaultTerminal, picture: &str, columns: u16, release: &Release, demo: bool) -> io::Result<bool> {
    // 1. Ask: Update now, See the changelog or Not now.
    let mut choice = 0;
    let options_row = 2 + if release.notes.is_empty() { 0 } else { release.notes.len() + 2 };
    loop {
        match pick(terminal, picture, columns, "Velora Terminal update", "ycn", &mut choice, |choice| (choices(release, choice), options_row))? {
            Some(0) => break,
            Some(1) => show_changelog(terminal, picture, columns, release)?,
            _ => return Ok(false),
        }
    }
    let _ = ratatui::crossterm::execute!(io::stdout(), ratatui::crossterm::event::DisableMouseCapture);
    install(terminal, picture, columns, release, demo)
}

/// Downloads a version and puts it in the place of this one, newer or older. True when it did.
fn install(terminal: &mut ratatui::DefaultTerminal, picture: &str, columns: u16, release: &Release, demo: bool) -> io::Result<bool> {
    // 2. Download it with a percent bar. curl writes the file; we watch it grow.
    let download = std::env::temp_dir().join(format!("velora-{}{}", release.version, if WINDOWS { ".exe" } else { ".tar.gz" }));
    let _ = std::fs::remove_file(&download);
    let mut curl = Command::new(CURL)
        .args(["-s", "-f", "-L", "-o"])
        .arg(&download)
        .arg(&release.url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let progress = |terminal: &mut ratatui::DefaultTerminal, got: u64, message: &str, color: Color| {
        terminal.draw(|frame| {
            header(frame, columns, "Velora Terminal");
            let area = frame.area();
            let ratio = (got as f64 / release.size.max(1) as f64).min(1.0);
            let title = Line::from(format!("  Downloading v{}…", release.version)).fg(TEXT);
            frame.render_widget(Paragraph::new(title), Rect { y: 4, height: 1, ..area });
            let bar = Gauge::default()
                .gauge_style(ratatui::style::Style::new().fg(ACCENT).bg(Color::Rgb(50, 50, 50)))
                .ratio(ratio)
                .label(format!("{:.0}%", ratio * 100.0));
            frame.render_widget(bar, Rect { x: 2, y: 6, width: area.width.saturating_sub(4).min(60), height: 1 });
            let detail = Line::from(format!("  {} of {}", megabytes(got), megabytes(release.size))).fg(DIM);
            frame.render_widget(Paragraph::new(vec![detail, Line::from(""), Line::from(format!("  {message}")).fg(color)]), Rect { y: 8, height: 3, ..area });
            crate::ui::fit_colours(frame);
        })
        .map(|_| ()) // only whether drawing worked matters
    };
    let finished = loop {
        let got = std::fs::metadata(&download).map_or(0, |file| file.len());
        progress(terminal, got, "Esc cancels", DIM)?;
        draw_logo(picture)?;
        if let Some(status) = curl.try_wait()? {
            break status.success();
        }
        if event::poll(Duration::from_millis(100))?
            && let Event::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
            && key.code == KeyCode::Esc
        {
            let _ = curl.kill();
            let _ = curl.wait();
            let _ = std::fs::remove_file(&download);
            return Ok(false);
        }
    };
    let got = std::fs::metadata(&download).map_or(0, |file| file.len());
    if !finished || got != release.size {
        let _ = std::fs::remove_file(&download);
        progress(terminal, got, "The download failed. Check your internet and try again. (Enter)", ERROR)?;
        wait_for_enter()?;
        return Ok(false);
    }

    if demo {
        let _ = std::fs::remove_file(&download);
        progress(terminal, got, "✓ Demo finished: it downloaded fine. Nothing was changed. (Enter)", BLUE)?;
        wait_for_enter()?;
        return Ok(false);
    }

    // 3. Swap it in. A running program can't be overwritten, but it can be renamed, so the old
    //    one steps aside (it is deleted next time) and the new one takes its name.
    let exe = std::env::current_exe()?;
    // On Linux and macOS it comes packed (that keeps it a program): take it out, next to the old one.
    let fresh = exe.with_file_name("velora.new");
    if !WINDOWS {
        let unpacked = Command::new("tar").arg("-xzOf").arg(&download).arg("velora").stdin(Stdio::null()).stdout(std::fs::File::create(&fresh)?).status();
        if !unpacked.is_ok_and(|status| status.success()) {
            let _ = std::fs::remove_file(&fresh);
            progress(terminal, got, "The download is broken. Velora wasn't changed. Try again. (Enter)", ERROR)?;
            wait_for_enter()?;
            return Ok(false);
        }
        std::fs::set_permissions(&fresh, std::fs::metadata(&exe)?.permissions())?;
    }
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let aside = exe.with_file_name(format!("velora.updated-{stamp}{}", if WINDOWS { ".exe" } else { "" }));
    std::fs::rename(&exe, &aside)?;
    if let Err(e) = if WINDOWS { std::fs::copy(&download, &exe).map(|_| ()) } else { std::fs::rename(&fresh, &exe) } {
        let _ = std::fs::rename(&aside, &exe); // put the old one back
        progress(terminal, got, &format!("Couldn't install it: {e}. Velora wasn't changed. (Enter)"), ERROR)?;
        wait_for_enter()?;
        return Ok(false);
    }
    let _ = std::fs::remove_file(&download);
    progress(terminal, got, &format!("✓ You have v{} now. Press Enter to start it.", release.version), BLUE)?;
    wait_for_enter()?;
    *RESTART.lock().unwrap_or_else(|e| e.into_inner()) = Some(exe);
    Ok(true)
}

fn wait_for_enter() -> io::Result<()> {
    loop {
        if let Event::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
            && matches!(key.code, KeyCode::Enter | KeyCode::Esc)
        {
            return Ok(());
        }
    }
}

/// `velora --update-demo`: the update page with the real download, without installing it.
pub(crate) fn demo() -> io::Result<()> {
    match latest() {
        Ok(mut release) => {
            release.version = format!("{} (demo)", release.version);
            run(&crate::setup::theme(), &release, true).map(|_| ())
        }
        Err(why) => {
            println!("Couldn't check for updates: {why}.");
            Ok(())
        }
    }
}

#[cfg(test)]
pub(crate) fn for_preview(releases: &str) -> Release {
    parse(releases).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions_as_numbers() {
        assert!(numbers("1.10.0") > numbers("1.9.9"));
        assert!(numbers("v2.0.0") > numbers("1.99.0"));
        assert!(!is_newer(env!("CARGO_PKG_VERSION")));
        assert!(is_newer("99.0.0"));
    }

    #[test]
    fn reads_githubs_answer() {
        let json = r#"[
            {"tag_name":"v2.1.0","draft":true,"assets":[]},
            {"tag_name":"v2.0.0","body":"- **Updates:** type `update`\r\n- A percent bar\n\nAlready have Velora? x","assets":[
                {"name":"notes.txt","size":5,"browser_download_url":"https://x/notes.txt"},
                {"name":"OURS","size":1234,"browser_download_url":"https://x/Velora"}]},
            {"tag_name":"v1.7.0","body":"- Older","assets":[]}]"#;
        let chip = if crate::os::MAC { std::env::consts::ARCH.replace("aarch64", "arm64") } else { std::env::consts::ARCH.into() };
        let ours = if WINDOWS { "Velora-Setup.exe".to_string() } else { format!("velora-{}-{chip}.tar.gz", if crate::os::MAC { "macos" } else { "linux" }) };
        assert_eq!(parse(&json.replace("OURS", if WINDOWS { "velora-linux-x86_64.tar.gz" } else { "Velora-Setup.exe" })), None); // another system's
        let release = parse(&json.replace("OURS", &ours)).unwrap();
        assert_eq!(release.version, "2.0.0");
        assert_eq!(release.notes, ["Updates: type update", "A percent bar"]);
        assert_eq!((release.url.as_str(), release.size), ("https://x/Velora", 1234));
        assert_eq!(release.history.iter().map(|(version, _)| version.as_str()).collect::<Vec<_>>(), ["2.0.0", "1.7.0"]);
        assert_eq!(parse(r#"[{"tag_name":"v1","assets":[]}]"#), None);
        assert_eq!(parse("[]"), None);
    }

    #[test]
    fn lists_older_versions_to_go_back_to() {
        let chip = if crate::os::MAC { std::env::consts::ARCH.replace("aarch64", "arm64") } else { std::env::consts::ARCH.into() };
        let ours = if WINDOWS { "Velora-Setup.exe".to_string() } else { format!("velora-{}-{chip}.tar.gz", if crate::os::MAC { "macos" } else { "linux" }) };
        let release = |tag: &str, name: &str, draft: bool| serde_json::json!({"tag_name": tag, "draft": draft, "body": "- Undo", "assets": [{"name": name, "size": 5, "browser_download_url": format!("https://x/{tag}")}]});
        let json = serde_json::json!([
            release("v2.4.0", &ours, false), release("v2.3.0", &ours, false), release("v2.0.9", &ours, false), release("v2.0.10", &ours, false),
            release("v2.2.0", "notes.txt", false), release("v2.1.0", &ours, true), release("v1.11.3", &ours, false)
        ]).to_string();
        let found = older(&json, "2.4.0");
        // Not this version, not one without a download for this computer, no draft, no Rusty Terminal; 2.0.10 is newer than 2.0.9.
        assert_eq!(found.iter().map(|release| release.version.as_str()).collect::<Vec<_>>(), ["2.3.0", "2.0.10", "2.0.9"]);
        assert_eq!(found[1].url, "https://x/v2.0.10");
        assert!(older("no internet", "2.4.0").is_empty());
        let (lines, first) = older_list(&found, 1);
        assert!(lines[first + 2].to_string().starts_with("│ › 2. v2.0.10  (0.0 MB download)  "));
        assert_eq!(lines[first + 1].width(), lines[first + 2].width());
    }

    #[test]
    fn reads_the_version_from_the_link() {
        assert_eq!(version_in("https://github.com/a/b/releases/tag/v2.10.7\n").as_deref(), Some("2.10.7"));
        assert_eq!(version_in(""), None); // no internet
    }
}
