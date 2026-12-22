//! Copy and paste. Drag over text with the mouse, then Ctrl+C copies it. Pasted text (Ctrl+V) arrives as very
//! fast typing, so it is collected here first: a new line in it must not press Enter.

use std::time::Duration;

use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui::style::Modifier;
use ratatui::text::Span;

use crate::App;

/// Text you dragged over: from where to where (column, row), and the text there when last drawn.
#[derive(Default)]
pub(crate) struct Drag {
    pub(crate) from: (u16, u16),
    pub(crate) to: (u16, u16),
    pub(crate) text: String,
}

impl App {
    /// Marks the dragged text on the drawn screen, and remembers it for copying.
    pub(crate) fn mark_drag(&mut self, screen: &mut Buffer) {
        let Some(drag) = self.drag.as_mut().filter(|drag| drag.from != drag.to) else { return };
        let rows = dragged_rows(drag.from, drag.to, screen.area.width, screen.area.height);
        drag.text = text_in(screen, &rows);
        let (letters, behind) = crate::ui::selected_colours(&self.theme);
        for (y, first, last) in rows {
            for x in first..=last {
                // Not over the logo: drawing letters there would wipe the picture.
                if self.logo_at.is_none_or(|(lx, ly)| x < lx || x >= lx + self.logo_columns || y < ly || y >= ly + 3) {
                    let cell = &mut screen[(x, y)];
                    (cell.fg, cell.bg) = (letters, behind);
                    cell.modifier.remove(Modifier::REVERSED | Modifier::DIM);
                }
            }
        }
    }

    /// Copies text and shows "copied 12 chars" for a moment.
    pub(crate) fn copy(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        match set_clipboard(text) {
            Ok(()) => self.copied = Some((text.chars().count(), std::time::Instant::now())),
            Err(e) => self.say(&format!("x Could not copy: {e}"), crate::ui::ERROR),
        }
    }

    /// The typed letter, plus everything that came right behind it: more than one letter is a paste
    /// (or Velora was busy while you typed).
    pub(crate) fn typed_or_pasted(&mut self, first: char) -> std::io::Result<String> {
        let mut keys = String::from(first);
        // A long paste comes in parts, so once there is more than one letter, wait a moment for the rest.
        // (Longer once there are more lines: an Enter that comes too late would run half of the code.)
        while event::poll(Duration::from_millis(if keys.contains('\n') { 50 } else if keys.len() > first.len_utf8() { 10 } else { 0 }))? {
            match event::read()? {
                Event::Key(key) if key.kind != KeyEventKind::Press => {} // a key going up again
                Event::Key(key) if matches!(key.code, KeyCode::Char(_) | KeyCode::Enter | KeyCode::Tab) => keys.push(match key.code {
                    KeyCode::Char(c) => c,
                    KeyCode::Enter => '\n',
                    _ => '\t',
                }),
                other => {
                    self.waiting.push(other);
                    break;
                }
            }
        }
        // Python code and questions keep their lines; a command is one line.
        let (text, enter) = tidy(&keys, self.python || self.mode.is_ai());
        if enter {
            self.waiting.insert(0, Event::Key(KeyCode::Enter.into()));
        }
        Ok(text)
    }
}

/// Pasting several lines doesn't run them: they stay lines (`keep`), or become one line with spaces.
/// Is there only one Enter, at the very end? Then it is a real one: (the text, true).
fn tidy(keys: &str, keep: bool) -> (String, bool) {
    let enter = keys.find('\n') == Some(keys.len() - 1);
    let text = keys.trim_end_matches('\n');
    (if keep { text.replace('\t', "    ") } else { text.replace(['\n', '\t'], " ") }, enter)
}

#[cfg(windows)]
type Handle = *mut std::ffi::c_void;

#[cfg(windows)]
#[link(name = "user32")]
unsafe extern "system" {
    fn OpenClipboard(window: Handle) -> i32;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(format: u32, memory: Handle) -> Handle;
    fn CloseClipboard() -> i32;
}
#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GlobalAlloc(flags: u32, bytes: usize) -> Handle;
    fn GlobalLock(memory: Handle) -> Handle;
    fn GlobalUnlock(memory: Handle) -> i32;
    fn GlobalFree(memory: Handle) -> Handle;
}

/// Puts text on the Windows clipboard.
#[cfg(windows)]
fn set_clipboard(text: &str) -> std::io::Result<()> {
    if cfg!(test) {
        return Ok(()); // tests leave your clipboard alone
    }
    use std::io::Error;
    // Windows wants UTF-16 with a 0 at the end, and \r\n for new lines.
    let wide: Vec<u16> = text.replace('\n', "\r\n").encode_utf16().chain([0]).collect();
    unsafe {
        // Another program may be using the clipboard: try for a moment.
        let mut tries = 0;
        while OpenClipboard(std::ptr::null_mut()) == 0 {
            tries += 1;
            if tries == 10 {
                return Err(Error::last_os_error());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let memory = GlobalAlloc(2, wide.len() * 2); // 2 = memory that can be handed to Windows
        let place = if memory.is_null() { memory } else { GlobalLock(memory) };
        let mut result = Ok(());
        if place.is_null() {
            result = Err(Error::last_os_error());
        } else {
            std::ptr::copy_nonoverlapping(wide.as_ptr(), place.cast(), wide.len());
            GlobalUnlock(memory);
            EmptyClipboard();
            if SetClipboardData(13, memory).is_null() { // 13 = Unicode text; Windows owns the memory now
                result = Err(Error::last_os_error());
                GlobalFree(memory);
            }
        }
        CloseClipboard();
        result
    }
}

/// Puts text on the clipboard with the system's own program. Without one (or far away, over ssh) the terminal
/// itself is asked to do it (OSC 52).
#[cfg(not(windows))]
fn set_clipboard(text: &str) -> std::io::Result<()> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    if cfg!(test) {
        return Ok(()); // tests leave your clipboard alone
    }
    let programs: &[&[&str]] = if crate::os::MAC {
        &[&["pbcopy"]]
    } else if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        &[&["wl-copy"], &["xclip", "-selection", "clipboard"]]
    } else if std::env::var_os("DISPLAY").is_some() {
        &[&["xclip", "-selection", "clipboard"], &["xsel", "-ib"]]
    } else {
        &[]
    };
    for program in programs {
        let started = Command::new(program[0]).args(&program[1..]).env("LC_CTYPE", "UTF-8").stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
        let Ok(mut child) = started else { continue };
        let written = child.stdin.take().is_some_and(|mut input| input.write_all(text.as_bytes()).is_ok());
        if child.wait()?.success() && written {
            return Ok(());
        }
    }
    let mut out = std::io::stdout();
    write!(out, "\x1b]52;c;{}\x07", crate::base64(text.as_bytes()))?;
    out.flush()
}

/// The rows of a drag, top to bottom: (row, first column, last column).
fn dragged_rows(from: (u16, u16), to: (u16, u16), width: u16, height: u16) -> Vec<(u16, u16, u16)> {
    let (start, end) = if (from.1, from.0) <= (to.1, to.0) { (from, to) } else { (to, from) };
    let last = width.saturating_sub(1);
    (start.1..=end.1.min(height.saturating_sub(1)))
        .map(|y| (y, if y == start.1 { start.0.min(last) } else { 0 }, if y == end.1 { end.0.min(last) } else { last }))
        .collect()
}

/// One row's text from a column to a column. What comes before it becomes spaces, and so do Velora's line marks.
fn row_text(screen: &Buffer, y: u16, first: u16, last: u16) -> String {
    let mut line = " ".repeat(first as usize);
    let mut x = first;
    while x <= last {
        let symbol = screen[(x, y)].symbol();
        line += if x < 4 && ["▎", "└"].contains(&symbol) { " " } else { symbol };
        x += Span::raw(symbol).width().max(1) as u16; // 🦀 covers two columns
    }
    line.trim_end().to_string()
}

/// The text in those rows, without the empty space Velora puts before and after its lines.
/// shortcut: a long line that wraps on screen is copied as two lines, until lines keep where they wrapped.
fn text_in(screen: &Buffer, rows: &[(u16, u16, u16)]) -> String {
    // The space all rows start with (as whole rows, wherever the drag began) isn't part of the text.
    let whole = rows.iter().map(|&(y, _, _)| row_text(screen, y, 0, screen.area.width - 1)).filter(|line| !line.is_empty());
    let shared = whole.map(|line| line.len() - line.trim_start_matches(' ').len()).min().unwrap_or(0);
    let cut = |&(y, first, last): &(u16, u16, u16)| {
        row_text(screen, y, first, last).get(shared.max(first as usize)..).unwrap_or("").to_string()
    };
    rows.iter().map(cut).collect::<Vec<_>>().join("\n").trim_matches('\n').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_what_you_drag_over() {
        let screen = Buffer::with_lines(["▎ Hello 🦀 there   ", "  └ fn main() {    ", "        let a = 1; ", "    }              "]);
        let copy = |from, to| text_in(&screen, &dragged_rows(from, to, 19, 4));
        assert_eq!(copy((2, 0), (6, 0)), "Hello");
        assert_eq!(copy((6, 0), (2, 0)), "Hello"); // dragged backwards
        assert_eq!(copy((8, 0), (15, 0)), "🦀 there");
        assert_eq!(copy((0, 1), (18, 3)), "fn main() {\n    let a = 1;\n}"); // code keeps its own spaces
        assert_eq!(copy((7, 1), (17, 2)), "main() {\n    let a = 1;");
        assert_eq!(copy((17, 0), (18, 0)), ""); // only empty space
    }

    #[test]
    fn a_paste_stays_in_the_input() {
        assert_eq!(tidy("a", false), ("a".into(), false));
        assert_eq!(tidy("theme rust\n", false), ("theme rust".into(), true)); // typed fast: Enter still works
        assert_eq!(tidy("let a = 1;\nlet b = 2;\n", false), ("let a = 1; let b = 2;".into(), false));
    }

    #[test]
    fn a_drag_marks_text_and_a_click_still_clicks() {
        use ratatui::crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
        let mut app = App::new();
        app.say("  https://example.com", ratatui::style::Color::White);
        let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
        let size = ratatui::layout::Size::new(100, 30);
        let mouse = |kind, column, row| MouseEvent { kind, column, row, modifiers: KeyModifiers::NONE };
        terminal.draw(|frame| app.draw(frame)).unwrap();
        let link = app.clickable.iter().find(|(_, click)| matches!(click, crate::ui::Click::Link(_))).unwrap().0;
        let lines = app.lines.len();
        app.mouse(mouse(MouseEventKind::Down(MouseButton::Left), 0, link.y), size);
        app.mouse(mouse(MouseEventKind::Drag(MouseButton::Left), 40, link.y), size);
        terminal.draw(|frame| { app.draw(frame); app.mark_drag(frame.buffer_mut()) }).unwrap();
        assert_eq!(app.drag.as_ref().unwrap().text, "https://example.com");
        let cell = &terminal.backend().buffer()[(4, link.y)];
        assert_eq!((cell.fg, cell.bg), crate::ui::selected_colours(&app.theme)); // blue behind it
        app.mouse(mouse(MouseEventKind::Up(MouseButton::Left), 40, link.y), size);
        assert!(app.copied.is_none()); // only marked so far: "copied" shows after Ctrl+C
        assert_eq!(app.lines.len(), lines); // and the link was not opened
        app.copy("https://example.com");
        assert_eq!(app.copied.unwrap().0, 19);
    }
}
