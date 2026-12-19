//! Updates: Rusty asks GitHub for the newest release, says when there is one, and `update` shows a
//! page where you pick Update now or Not now. Updating downloads the new Rusty with a percent bar,
//! swaps it in and starts it again. Downloads use curl, which comes with Windows.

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

use crate::ui::{ACCENT, BLUE, ERROR, TEXT};

/// Where new versions are published (GitHub Releases).
const REPO: &str = "crumbsssssss/rusty-terminal";
const DIM: Color = Color::Rgb(136, 136, 136);

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Release {
    pub(crate) version: String, // like "1.7.0"
    notes: Vec<String>,         // what's new, from the release's description
    url: String,                // where the new .exe downloads from
    size: u64,                  // its size in bytes, for the percent bar
}

/// The newest release, once the check at start has finished (None until then, or if it failed).
static FOUND: Mutex<Option<Release>> = Mutex::new(None);
/// Set after an update to the new program: when Rusty closes, main starts it.
static RESTART: Mutex<Option<PathBuf>> = Mutex::new(None);

/// "1.10.2" -> [1, 10, 2], so 1.10 counts as newer than 1.9 (comparing text would say no).
fn numbers(version: &str) -> Vec<u32> {
    version.trim_start_matches('v').split('.').map(|part| part.parse().unwrap_or(0)).collect()
}

pub(crate) fn is_newer(version: &str) -> bool {
    numbers(version) > numbers(env!("CARGO_PKG_VERSION"))
}

/// Reads GitHub's answer about the latest release.
fn parse(json: &str) -> Option<Release> {
    let json: serde_json::Value = serde_json::from_str(json).ok()?;
    let asset = json["assets"].as_array()?.iter().find(|asset| asset["name"].as_str().is_some_and(|name| name.ends_with(".exe")))?;
    Some(Release {
        version: json["tag_name"].as_str()?.trim_start_matches('v').to_string(),
        notes: json["body"].as_str().unwrap_or("").lines().map(|line| line.trim().trim_start_matches(['-', '*']).trim().to_string()).filter(|line| !line.is_empty()).take(6).collect(),
        url: asset["browser_download_url"].as_str()?.to_string(),
        size: asset["size"].as_u64()?,
    })
}

/// Asks GitHub for the newest release. Err says why it couldn't.
pub(crate) fn latest() -> Result<Release, String> {
    let out = Command::new("curl.exe")
        .args(["-s", "-f", "-L", "--max-time", "10", "-H", "User-Agent: rusty-terminal"])
        .arg(format!("https://api.github.com/repos/{REPO}/releases/latest"))
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|_| "curl is missing".to_string())?;
    if !out.status.success() {
        return Err("couldn't reach GitHub (no internet, or no release yet)".into());
    }
    parse(&String::from_utf8_lossy(&out.stdout)).ok_or_else(|| "GitHub's answer had no Rusty download".into())
}

/// Starts the check in the background (so Rusty opens at once) and tidies up after an old update.
pub(crate) fn check_in_background() {
    std::thread::spawn(|| {
        // The version an update replaced was kept next to the program; it can go now.
        if let Some(dir) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(PathBuf::from)) {
            for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                if entry.file_name().to_string_lossy().starts_with("rusty-terminal.updated-") {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
        if let Ok(release) = latest() {
            *FOUND.lock().unwrap_or_else(|e| e.into_inner()) = Some(release);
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

fn megabytes(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1_048_576.0)
}

/// The update page. Returns true when Rusty was updated (then it should close and start again).
/// The caller has already left Rusty's screen, and comes back to it afterwards.
pub(crate) fn run(theme: &str, release: &Release, demo: bool) -> io::Result<bool> {
    let (width, height) = crate::cell_pixels().unwrap_or((10, 20));
    let size = 3 * height as usize;
    let columns = size.div_ceil(width as usize) as u16 + 1;
    let picture = crate::logo::sixel(theme, size);
    let mut terminal = ratatui::init();
    let result = pages(&mut terminal, &picture, columns, release, demo);
    ratatui::restore();
    result
}

fn pages(terminal: &mut ratatui::DefaultTerminal, picture: &str, columns: u16, release: &Release, demo: bool) -> io::Result<bool> {
    // 1. Ask: Update now or Not now (Up/Down and Enter, Y or N, or click).
    let mut choice = 0;
    let mut drawn = false;
    let _ = ratatui::crossterm::execute!(io::stdout(), ratatui::crossterm::event::EnableMouseCapture);
    loop {
        terminal.draw(|frame| {
            header(frame, columns, "Rusty Terminal update");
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
            for (i, option) in ["Update now", "Not now"].iter().enumerate() {
                lines.push(if i == choice {
                    Line::from(vec![Span::from("  › ").fg(BLUE).bold(), Span::from(*option).fg(BLUE).bold()])
                } else {
                    Line::from(format!("    {option}")).fg(TEXT)
                });
            }
            lines.extend([Line::from(""), Line::from("  ↑↓ pick   Enter choose   Y update   N or Esc not now").fg(DIM)]);
            let area = frame.area();
            frame.render_widget(Paragraph::new(lines), Rect { y: 4, height: area.height.saturating_sub(4), ..area });
        })?;
        if !drawn {
            draw_logo(picture)?;
            drawn = true;
        }
        let options_row = 4 + 2 + if release.notes.is_empty() { 0 } else { release.notes.len() as u16 + 2 };
        match event::read()? {
            Event::Key(key) if key.kind == KeyEventKind::Press => match key.code {
                KeyCode::Up | KeyCode::Down | KeyCode::Tab => choice = 1 - choice,
                KeyCode::Enter if choice == 0 => break,
                KeyCode::Char('y' | 'Y') => break,
                KeyCode::Enter | KeyCode::Esc | KeyCode::Char('n' | 'N') => return Ok(false),
                _ => {}
            },
            Event::Mouse(mouse) if matches!(mouse.kind, event::MouseEventKind::Down(_)) => match mouse.row.checked_sub(options_row) {
                Some(0) => break,
                Some(1) => return Ok(false),
                _ => {}
            },
            Event::Resize(..) => drawn = false,
            _ => {}
        }
    }
    let _ = ratatui::crossterm::execute!(io::stdout(), ratatui::crossterm::event::DisableMouseCapture);

    // 2. Download it with a percent bar. curl writes the file; we watch it grow.
    let download = std::env::temp_dir().join(format!("rusty-terminal-{}.exe", release.version));
    let _ = std::fs::remove_file(&download);
    let mut curl = Command::new("curl.exe")
        .args(["-s", "-f", "-L", "-o"])
        .arg(&download)
        .arg(&release.url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let progress = |terminal: &mut ratatui::DefaultTerminal, got: u64, message: &str, color: Color| {
        terminal.draw(|frame| {
            header(frame, columns, "Rusty Terminal update");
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
        progress(terminal, got, "The download failed. Check your internet and type update to try again. (Enter)", ERROR)?;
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
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let aside = exe.with_file_name(format!("rusty-terminal.updated-{stamp}.exe"));
    std::fs::rename(&exe, &aside)?;
    if let Err(e) = std::fs::copy(&download, &exe) {
        let _ = std::fs::rename(&aside, &exe); // put the old one back
        progress(terminal, got, &format!("Couldn't install it: {e}. Rusty wasn't changed. (Enter)"), ERROR)?;
        wait_for_enter()?;
        return Ok(false);
    }
    let _ = std::fs::remove_file(&download);
    progress(terminal, got, &format!("✓ Updated to v{}. Press Enter to start it.", release.version), BLUE)?;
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

/// `rusty-terminal --update-demo`: the update page with the real download, without installing it.
pub(crate) fn demo() -> io::Result<()> {
    match latest() {
        Ok(mut release) => {
            release.version = format!("{} (demo)", release.version);
            let theme = std::fs::read_to_string(crate::commands::data_dir().join("theme.txt")).unwrap_or_else(|_| "claude".into());
            run(theme.trim(), &release, true).map(|_| ())
        }
        Err(why) => {
            println!("Couldn't check for updates: {why}.");
            Ok(())
        }
    }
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
        let json = r#"{"tag_name":"v1.7.0","body":"- Updates\r\n- A percent bar","assets":[
            {"name":"notes.txt","size":5,"browser_download_url":"https://x/notes.txt"},
            {"name":"Rusty-Terminal-Setup.exe","size":1234,"browser_download_url":"https://x/Rusty.exe"}]}"#;
        let release = parse(json).unwrap();
        assert_eq!(release.version, "1.7.0");
        assert_eq!(release.notes, ["Updates", "A percent bar"]);
        assert_eq!((release.url.as_str(), release.size), ("https://x/Rusty.exe", 1234));
        assert_eq!(parse(r#"{"tag_name":"v1","assets":[]}"#), None);
    }
}
