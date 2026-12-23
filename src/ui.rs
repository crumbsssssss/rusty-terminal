// The look of Velora Terminal: colours and the screen layout.
// The style follows Claude Code's terminal screen: no boxes, just text on the terminal's dark background.

use ratatui::Frame;
use ratatui::layout::Constraint::{Length, Min};
use ratatui::layout::{Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::{App, Mode};
use crate::ask::{Ai, Pick, any_ai};
use crate::os::WINDOWS;
use crate::question::Card;

// The colours, picked from Claude Code's screen. Change them here to restyle the whole app.
pub const ACCENT: Color = Color::Rgb(215, 119, 87); // Claude's salmon: notices and the mode line
pub const SKY: Color = Color::Rgb(90, 165, 230); // python mode
/// Claude's and Codex's own colours, for when both are on the screen. The same in every theme (darker on a light one).
pub const CLAUDE: Color = Color::Rgb(216, 119, 87);
pub const CODEX: Color = Color::Rgb(140, 170, 255);
pub const RUST: Color = Color::Rgb(198, 166, 250); // rust mode: a theme mixes it from its own two colours
pub const BLUE: Color = Color::Rgb(177, 185, 249); // highlighted words, like command names
pub const TEXT: Color = Color::Rgb(220, 220, 220); // normal text
pub const ERROR: Color = Color::Rgb(255, 107, 107); // errors: red bar and red text
const GREY: Color = Color::Rgb(85, 85, 85); // a model your plan can't use
pub(crate) const DIM: Color = Color::Rgb(136, 136, 136); // paths, hints, descriptions, "└"
const COMMAND_BG: Color = Color::Rgb(55, 55, 55); // the gray band behind commands the user ran
const ON_BLUE: Color = Color::Rgb(18, 18, 28); // selected text: dark letters on BLUE
const CODE: Color = Color::Rgb(140, 150, 205); // code blocks in Claude's answers
// Not shown as is: marks output lines that are Claude's answer (askclaude), which get Claude's look.
pub const ANSWER: Color = Color::Rgb(221, 221, 221);
// The same for what an agent does, on its page.
pub const WORK: Color = Color::Rgb(222, 222, 222);

/// The themes, as (name, what it looks like). `theme NAME` picks one.
pub(crate) const THEMES: [(&str, &str); 17] = [
    ("default", "Velora's own colours"),
    ("rust", "warm rusty orange"),
    ("ocean", "cool blues and teal"),
    ("light", "dark text on a light background"),
    ("dark", "black and white"),
    ("forest", "greens on a dark forest floor"),
    ("grape", "purple and pink"),
    ("matrix", "green hacker text on black"),
    ("sunset", "warm orange, gold and plum"),
    ("midnight", "deep navy blue and silver"),
    ("coffee", "browns and cream"),
    ("candy", "pink and mint"),
    ("neon", "bright cyan and magenta"),
    ("gold", "amber and gold on black"),
    ("snow", "soft blue on white"),
    ("dev", "soft dark grey, with orange and blue"),
    ("mine", "your own colours (type color to pick them, the logo too)"),
];

/// The newer themes as plain colour lists, in this order:
/// accent, highlight, shimmer, text, dim, command band, code, background.
const PALETTES: [(&str, [(u8, u8, u8); 8]); 11] = [
    ("forest", [(108, 190, 110), (196, 222, 120), (190, 240, 180), (222, 232, 214), (128, 150, 124), (30, 52, 34), (150, 210, 150), (14, 22, 16)]),
    ("grape", [(186, 130, 240), (240, 150, 210), (228, 204, 255), (232, 224, 242), (146, 132, 166), (52, 36, 72), (200, 170, 250), (20, 14, 28)]),
    ("matrix", [(0, 255, 102), (140, 255, 170), (210, 255, 220), (0, 222, 92), (0, 130, 55), (0, 48, 20), (90, 255, 140), (0, 0, 0)]),
    ("sunset", [(255, 140, 90), (255, 205, 110), (255, 218, 175), (245, 228, 220), (170, 135, 140), (72, 36, 54), (255, 172, 140), (30, 18, 28)]),
    ("midnight", [(120, 150, 255), (190, 200, 230), (200, 215, 255), (220, 226, 240), (120, 130, 160), (26, 34, 64), (160, 180, 255), (10, 14, 30)]),
    ("coffee", [(214, 160, 100), (240, 210, 160), (250, 225, 190), (238, 226, 210), (150, 125, 105), (62, 44, 32), (226, 180, 130), (28, 20, 15)]),
    ("candy", [(255, 120, 190), (120, 230, 190), (255, 200, 230), (250, 236, 244), (170, 140, 160), (70, 34, 58), (150, 240, 210), (34, 18, 30)]),
    ("neon", [(0, 240, 255), (255, 60, 220), (180, 250, 255), (235, 240, 255), (120, 120, 160), (40, 20, 60), (255, 120, 240), (8, 6, 18)]),
    ("gold", [(255, 190, 40), (255, 225, 130), (255, 235, 170), (240, 226, 190), (150, 130, 90), (50, 40, 12), (255, 205, 90), (0, 0, 0)]),
    ("snow", [(40, 110, 200), (0, 140, 160), (110, 170, 240), (35, 40, 50), (120, 128, 140), (222, 232, 245), (30, 90, 170), (248, 250, 253)]),
    ("dev", [(224, 128, 96), (140, 170, 255), (248, 188, 164), (226, 228, 234), (136, 140, 154), (44, 46, 56), (160, 186, 226), (28, 29, 35)]),
];

/// A theme recolours the finished screen: each colour above is swapped for the theme's version.
/// `background` is true for a cell's background colour.
pub(crate) fn themed(theme: &str, color: Color, background: bool) -> Color {
    let rgb = |r, g, b| Color::Rgb(r, g, b);
    if color == CLAUDE || color == CODEX {
        let light = matches!(themed(theme, Color::Reset, true), Color::Rgb(r, g, b) if r as u16 + g as u16 + b as u16 > 400);
        return if light { themed("light", if color == CLAUDE { ACCENT } else { BLUE }, false) } else { color };
    }
    if color == RUST
        && theme != "default"
        && let (Color::Rgb(r, g, b), Color::Rgb(x, y, z)) = (themed(theme, ACCENT, false), themed(theme, BLUE, false))
    {
        return rgb(r.midpoint(x), g.midpoint(y), b.midpoint(z));
    }
    if let Some(colours) = crate::mytheme::of(theme) {
        // Your own colours, or an extension's, in the same order as SLOTS in mytheme.rs.
        let slot = |i: usize| rgb(colours[i][0], colours[i][1], colours[i][2]);
        return match color {
            ACCENT => slot(0),
            BLUE => slot(1),
            SHIMMER => slot(2),
            TEXT | ANSWER | Color::White => slot(3),
            DIM | Color::DarkGray => slot(4),
            COMMAND_BG => slot(5),
            CODE => slot(6),
            Color::Reset if background => slot(7),
            ON_BLUE => slot(7),
            Color::Reset => slot(3),
            _ => color,
        };
    }
    if let Some((_, palette)) = PALETTES.iter().find(|(name, _)| *name == theme) {
        let pick = |i: usize| rgb(palette[i].0, palette[i].1, palette[i].2);
        return match color {
            ACCENT => pick(0),
            BLUE => pick(1),
            SHIMMER => pick(2),
            TEXT | ANSWER | Color::White => pick(3),
            DIM | Color::DarkGray => pick(4),
            COMMAND_BG => pick(5),
            CODE => pick(6),
            Color::Reset if background => pick(7),
            ON_BLUE => pick(7),
            Color::Reset => pick(3),
            _ => color, // errors stay red in every theme
        };
    }
    match (theme, color) {
        ("rust", ACCENT) => rgb(222, 98, 48),
        ("rust", BLUE) => rgb(247, 167, 97),
        ("rust", SHIMMER) => rgb(255, 196, 150),
        ("rust", TEXT) | ("rust", ANSWER) => rgb(236, 226, 214),
        ("rust", DIM) => rgb(158, 136, 120),
        ("rust", COMMAND_BG) => rgb(64, 42, 32),
        ("rust", CODE) => rgb(230, 150, 110),
        ("ocean", ACCENT) => rgb(80, 180, 230),
        ("ocean", BLUE) => rgb(110, 220, 200),
        ("ocean", SHIMMER) => rgb(175, 228, 252),
        ("ocean", TEXT) | ("ocean", ANSWER) => rgb(214, 230, 240),
        ("ocean", DIM) => rgb(120, 146, 168),
        ("ocean", COMMAND_BG) => rgb(24, 46, 66),
        ("ocean", CODE) => rgb(120, 200, 230),
        ("dark", Color::Reset) if background => rgb(0, 0, 0),
        ("dark", Color::Reset) | ("dark", TEXT) | ("dark", ANSWER) | ("dark", Color::White) => rgb(255, 255, 255),
        ("dark", ACCENT) => rgb(255, 255, 255),
        ("dark", BLUE) => rgb(200, 200, 200),
        ("dark", SHIMMER) => rgb(140, 140, 140),
        ("dark", DIM) | ("dark", Color::DarkGray) => rgb(130, 130, 130),
        ("dark", COMMAND_BG) => rgb(38, 38, 38),
        ("dark", CODE) => rgb(210, 210, 210),
        ("light", ON_BLUE) => rgb(250, 250, 246),
        ("light", Color::Reset) if background => rgb(250, 250, 246),
        ("light", Color::Reset) | ("light", TEXT) | ("light", ANSWER) | ("light", Color::White) => rgb(30, 30, 30),
        ("light", ACCENT) => rgb(186, 84, 50),
        ("light", BLUE) => rgb(60, 72, 200),
        ("light", SHIMMER) => rgb(235, 140, 105),
        ("light", DIM) | ("light", Color::DarkGray) => rgb(115, 115, 115),
        ("light", COMMAND_BG) => rgb(222, 222, 218),
        ("light", ERROR) | ("light", Color::LightRed) => rgb(196, 40, 40),
        ("light", CODE) => rgb(50, 90, 170),
        _ => color,
    }
}

/// Each AI has its own colour.
pub(crate) fn ai_colour(ai: Ai) -> Color {
    if ai == Ai::Claude { CLAUDE } else { CODEX }
}

/// The text of a row in a list. The one you're on is bold, in its colour.
fn row_style(picked: bool, colour: Color) -> Style {
    if picked { Style::new().fg(colour).bold() } else { Style::new().fg(TEXT) }
}

/// "✻ Pondering… (12s · ↓ 340 tokens)", like Claude Code. `start` makes each one begin with another verb.
fn thinking(who: &str, (colour, light_colour): (Color, Color), elapsed: std::time::Duration, tokens: u64, start: usize) -> Line<'static> {
    let frame_number = (elapsed.as_millis() / 180) as usize; // a new frame every 0.18 s
    let spin = SPINNER[frame_number % SPINNER.len()];
    let verb = VERBS[((elapsed.as_secs() / 4) as usize + start) % VERBS.len()]; // a new verb every 4 seconds
    // A light patch moves along the verb's letters, then waits a moment before the next sweep.
    let word = format!("{verb}…");
    let light = frame_number % (word.chars().count() + 8);
    // The space after the spinner changes colour each frame so it is always redrawn: some
    // spinner shapes come from a wider fallback font and would leave a sliver in that cell.
    let mut spans = vec![Span::from(spin.to_string()).fg(colour), Span::from(" ").fg(if frame_number % 2 == 0 { colour } else { DIM })];
    spans.extend(word.chars().enumerate().map(|(i, letter)| Span::from(letter.to_string()).fg(if i.abs_diff(light) <= 1 { light_colour } else { colour })));
    spans.push(Span::from(format!(" ({who}{}s · ↓ {} tokens)", elapsed.as_secs(), short_number(tokens))).fg(DIM));
    Line::from(spans)
}

/// Everything salmon becomes the blue of the highlighted words. It runs before the theme, which has its own two colours.
fn codex_blue(frame: &mut Frame) {
    for cell in frame.buffer_mut().content.iter_mut() {
        cell.fg = match cell.fg {
            ACCENT => BLUE,
            SHIMMER => TEXT,
            other => other,
        };
    }
}

/// The colours of text you select, in this theme: (letters, behind them).
pub(crate) fn selected_colours(theme: &str) -> (Color, Color) {
    (themed(theme, ON_BLUE, false), themed(theme, BLUE, false))
}

/// Last of all, the theme recolours every cell of the finished screen.
pub(crate) fn paint(theme: &str, frame: &mut Frame) {
    if theme != "default" {
        for cell in frame.buffer_mut().content.iter_mut() {
            cell.fg = themed(theme, cell.fg, false);
            cell.bg = themed(theme, cell.bg, true);
        }
    }
    fit_colours(frame);
}

/// For a terminal with only 256 colours: each colour becomes the nearest one it has.
pub(crate) fn fit_colours(frame: &mut Frame) {
    if crate::os::few_colours() {
        for cell in frame.buffer_mut().content.iter_mut() {
            for color in [&mut cell.fg, &mut cell.bg] {
                if let Color::Rgb(r, g, b) = *color {
                    *color = Color::Indexed(crate::os::nearest_colour([r, g, b]));
                }
            }
        }
    }
}

/// Windows Terminal draws a thin border (its padding) outside the app, in its own colour, black by
/// default. This asks it to use the theme's background there too (OSC 11), or its own again (OSC 111).
pub(crate) fn window_background(theme: &str) {
    use std::io::Write;
    let code = match themed(theme, Color::Reset, true) {
        Color::Rgb(r, g, b) => format!("\x1b]11;rgb:{r:02x}/{g:02x}/{b:02x}\x1b\\"),
        _ => "\x1b]111\x1b\\".to_string(),
    };
    let mut out = std::io::stdout();
    let _ = out.write_all(code.as_bytes());
    let _ = out.flush();
}

/// The same for text you select with Windows Terminal itself (Shift and drag): Velora's blue, or its own again
/// (OSC 17 and 117). An older Windows Terminal doesn't know these and does nothing.
pub(crate) fn selection_colour(theme: Option<&str>) {
    use std::io::Write;
    let code = match theme.map(|theme| selected_colours(theme).1) {
        Some(Color::Rgb(r, g, b)) => format!("\x1b]17;rgb:{r:02x}/{g:02x}/{b:02x}\x1b\\"),
        _ => "\x1b]117\x1b\\".to_string(),
    };
    let mut out = std::io::stdout();
    let _ = out.write_all(code.as_bytes()).and_then(|_| out.flush());
}

// While Claude works: a spinner that grows and shrinks, and a changing verb, like Claude Code.
// Claude Code's spinner on Windows. The "|" that seemed to come with it was the typing cursor
// flashing during redraws (fixed in main.rs), not these shapes.
const SPINNER: [char; 10] = ['·', '✢', '*', '✶', '✻', '✽', '✻', '✶', '*', '✢'];
const SHIMMER: Color = Color::Rgb(245, 178, 150); // the lighter salmon that sweeps across the verb
// Shown under the thinking line, one per question.
const TIPS: [&str; 9] = [
    "Type agents and a task to put a few agents on it at the same time",
    "Just type to say more while it works: it gets that when it's done",
    "Press Esc twice to stop the answer",
    "You can run other commands while it works (in a language's mode)",
    "Type usage to see your limits",
    "Type effort for harder or faster thinking",
    "Type note (text) to add an idea to your NOTES.md",
    "It can read your project's files, so ask about them",
    "Type model to pick a different model",
];
const VERBS: [&str; 12] = [
    "Thinking", "Pondering", "Crafting", "Brewing", "Musing", "Cooking", "Noodling", "Percolating", "Rusting", "Forging", "Tinkering", "Mulling",
];

const LIST_ROWS: usize = 7; // most commands the list shows at once

// Cut a line into pieces of at most `width` characters, so we know exactly
// how many screen rows the output takes and scrolling can land on the newest one.
// shortcut: counts chars, not display width, so wide emoji may get clipped; use unicode-width if that matters.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() || width == 0 {
        return vec![String::new()];
    }
    chars.chunks(width).map(|piece| piece.iter().collect()).collect()
}

/// The rows the input takes on screen: where each one starts (counted in letters), and its text. Pasted code has
/// its own lines, and long ones go on in the next row. A full row gets an empty one after it, for the cursor.
pub(crate) fn input_rows(text: &str, width: usize) -> Vec<(usize, String)> {
    let (mut rows, mut start) = (Vec::new(), 0);
    for line in text.split('\n') {
        let letters: Vec<char> = line.chars().collect();
        for row in 0..=letters.len() / width {
            rows.push((start + row * width, letters.iter().skip(row * width).take(width).collect()));
        }
        start += letters.len() + 1; // and the new line itself
    }
    rows
}

/// Dollars without extra zeros: $0, $1.5, $12.34. Under a cent it shows more, like $0.0033.
pub(crate) fn money(usd: f64) -> String {
    let text = if usd < 0.01 { format!("{usd:.4}") } else { format!("{usd:.2}") };
    format!("${}", text.trim_end_matches('0').trim_end_matches('.'))
}

// A token count the way Claude Code shows it: 340, or 1.2k from a thousand up.
pub(crate) fn short_number(n: u64) -> String {
    if n < 1000 { n.to_string() } else { format!("{:.1}k", n as f64 / 1000.0) }
}

// Add `text` to `rows`, wrapped to `width`. The first row starts with `first`, later rows
// with `indent`, so wrapped text lines up. The first `head.0` characters get the style `head.1`.
fn push_wrapped(rows: &mut Vec<Line<'static>>, text: &str, width: usize, first: Span<'static>, indent: &'static str, style: Style, head: (usize, Style)) {
    let room = width.saturating_sub(indent.chars().count());
    for (i, piece) in wrap(text, room).into_iter().enumerate() {
        let lead = if i == 0 { first.clone() } else { Span::styled(indent, style) };
        // Pad with spaces so a background colour fills the whole row.
        let piece = if style.bg.is_some() { format!("{piece:<room$}") } else { piece };
        let split = if i == 0 { head.0.min(piece.chars().count()) } else { 0 };
        let (start, rest): (String, String) = (piece.chars().take(split).collect(), piece.chars().skip(split).collect());
        rows.push(Line::from(vec![lead, Span::styled(start, style.patch(head.1)), Span::styled(rest, style)]));
    }
}

// push_wrapped, with the links, files and folders in the line underlined.
#[allow(clippy::too_many_arguments)]
fn push_places(rows: &mut Vec<Line<'static>>, text: &str, width: usize, first: Span<'static>, indent: &'static str, style: Style, head: (usize, Style), places: &[(String, Click)]) {
    if places.is_empty() {
        return push_wrapped(rows, text, width, first, indent, style, head);
    }
    let (start, rest): (String, String) = (text.chars().take(head.0).collect(), text.chars().skip(head.0).collect());
    let mut spans = vec![Span::styled(start, style.patch(head.1)), Span::styled(rest, style)];
    places.iter().for_each(|(place, _)| spans = underline(std::mem::take(&mut spans), place));
    push_spans(rows, spans, width, first, indent);
}

// Like push_wrapped, for a line made of pieces with different styles (Claude's answer).
fn push_spans(rows: &mut Vec<Line<'static>>, spans: Vec<Span<'static>>, width: usize, first: Span<'static>, indent: &'static str) {
    let room = width.saturating_sub(indent.chars().count()).max(1);
    // One (letter, style) pair per letter, so the line can be cut anywhere.
    let letters: Vec<(char, Style)> = spans.iter().flat_map(|span| span.content.chars().map(move |c| (c, span.style))).collect();
    if letters.is_empty() {
        rows.push(Line::from(first)); // an empty line in the answer
        return;
    }
    for (i, piece) in letters.chunks(room).enumerate() {
        let mut line = vec![if i == 0 { first.clone() } else { Span::from(indent) }];
        line.extend(piece.iter().map(|&(c, style)| Span::styled(c.to_string(), style)));
        rows.push(Line::from(line));
    }
}

// Claude answers in markdown. This styles one line of it like Claude Code does:
// **bold** turns bold, `code` turns blue, and "# Title" is a bold line. The ** and ` marks are dropped.
fn markdown(line: &str) -> Vec<Span<'static>> {
    let heading = line.starts_with('#') && line.trim_start_matches('#').starts_with(' ');
    let line = if heading { line.trim_start_matches('#').trim_start() } else { line };
    let style = |bold: bool, code: bool| match (bold, code) {
        (_, true) => Style::new().fg(BLUE),
        (true, false) => Style::new().fg(TEXT).bold(),
        (false, false) => Style::new().fg(TEXT),
    };
    let mut spans = Vec::new();
    let mut piece = String::new(); // the text since the style last changed
    let (mut bold, mut code) = (heading, false);
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        let bold_mark = c == '*' && !code && chars.peek() == Some(&'*');
        if c == '`' || bold_mark {
            spans.push(Span::styled(std::mem::take(&mut piece), style(bold, code)));
            if bold_mark {
                chars.next(); // skip the second *
                bold = !bold;
            } else {
                code = !code;
            }
        } else {
            piece.push(c);
        }
    }
    spans.push(Span::styled(piece, style(bold, code)));
    spans.retain(|span| !span.content.is_empty());
    spans
}

// For help lines like "  new <name>   make a new project": how many characters the
// command part takes (up to the first double space), so it can be shown in blue.
fn name_length(text: &str) -> usize {
    let body = text.trim_start();
    let indent = text.len() - body.len();
    body.find("  ").map_or(0, |end| body[..end].chars().count() + indent)
}

// How one output line should look, coloured like rustc colours its messages, judged by
// how the line starts. Returns the text style and a "head" (length and style) for the
// start of the line: a "4 |" gutter, or a command name in help.
fn output_style(text: &str, color: Color) -> (Style, (usize, Style)) {
    let plain = |c: Color| (Style::new().fg(c), (0, Style::new()));
    let line = text.trim_start();
    if color == BLUE {
        return (Style::new().fg(TEXT), (name_length(text), Style::new().fg(BLUE)));
    }
    if line.starts_with("error") || line.starts_with("warning") {
        return (Style::new().fg(Color::LightRed).bold(), (0, Style::new()));
    }
    if line.starts_with("-->") || line.starts_with("help:") || line.starts_with("= help") {
        return plain(BLUE);
    }
    if line.starts_with("note:") || line.starts_with("= note") {
        return plain(DIM);
    }
    // A code line: a line number (or nothing) and "|", then code or a "^^^" marker.
    match text.split_once('|') {
        Some((gutter, rest)) if gutter.chars().all(|c| c.is_ascii_digit() || c == ' ') => {
            let gutter = (gutter.chars().count() + 1, Style::new().fg(DIM));
            let rest = rest.trim_start();
            let fg = if rest.starts_with('^') { Color::LightRed } else if rest.starts_with('-') { BLUE } else { TEXT };
            (Style::new().fg(fg), gutter)
        }
        _ => plain(match color {
            Color::DarkGray => DIM,
            Color::Reset | Color::Gray | Color::White => TEXT,
            other => other, // errors stay red
        }),
    }
}

/// Something on screen that does something when clicked (see App::mouse in main.rs).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Click {
    ListRow(usize),   // a command in the suggestion list: run it, or fill it in when it needs more
    PickerRow(usize), // a choice in the model/effort list: pick it
    QuestionPage(usize), // another page of that card
    QuestionRow(usize), // a choice on Claude's question card: send it to Claude
    ApprovalRow(usize), // Yes / Yes to all / No on Claude's change card
    Link(String), // a web link: open it in the browser
    Setting(crate::ask::Pick), // the effort or a model at the bottom right: open its list
    Input,            // the input line: move the cursor there
    Run(String),      // a command: run it
    Command(String),  // a command that needs something from you: only type it
    File(String),     // a place in an error, like "src/main.rs:4:20": open it in VS Code
    AskAbout(String), // the "ask Claude" line under an error: Claude explains that error
    Agent(Option<String>), // a helper agent: open its page. None: back to your chat
    Mode,             // rust mode / claude mode: switch to the other one
    ApprovalPage(usize), // another page of that card
    Undo,             // the "Changed 2 files" line after an answer: takes that back
    SendNow(usize),   // a message that waits for the AI: stop the answer and send it
    Unsend(usize),    // the same message: don't send it
    Update,           // the "new version is out" notice: opens the update page
}

/// Is this output line an error or a "needs more" usage message? Those get an "ask Claude" line.
fn is_problem(text: &str, color: Color) -> bool {
    // Not the compiler's own red lines: a failed build ends with Velora's summary, which gets the one line.
    color == ERROR || text.starts_with("This command needs more")
}

/// Under a finished block of error lines: a clickable "? Ask AI about this" row.
fn end_problem(rows: &mut Vec<Line<'static>>, click_rows: &mut Vec<(usize, Click)>, problem: &mut Vec<String>) {
    if problem.is_empty() || !any_ai() {
        problem.clear();
        return; // nobody to ask: no "Ask Claude" link
    }
    click_rows.push((rows.len(), Click::AskAbout(problem.join("\n"))));
    // A blue link-like line right under the red ones.
    rows.push(Line::from(vec![
        Span::from("  ? ").fg(BLUE).bold(),
        Span::from("Ask AI about this").fg(BLUE).underlined(),
        Span::from(" ›").fg(BLUE),
    ]));
    problem.clear();
}

/// The file place in a compiler line like "  --> src/main.rs:4:20", if there is one.
pub(crate) fn error_place(text: &str) -> Option<String> {
    let place = text.trim_start().strip_prefix("--> ")?.trim();
    place.contains(".rs:").then(|| place.to_string())
}

/// The first web link in a line, like https://doc.rust-lang.org/book.
pub(crate) fn link_in(text: &str) -> Option<String> {
    let start = text.find("https://").or_else(|| text.find("http://"))?;
    let link = text[start..].split_whitespace().next()?.trim_end_matches(['.', ',', ';', ':', ')', ']', '>', '"', '\'', '`', '*']);
    Some(link.to_string())
}

/// The links, files and folders in a line: what to underline, and what a click on it opens.
fn places_in(text: &str) -> Vec<(String, Click)> {
    let file = |place: &str| (place.to_string(), Click::File(place.to_string()));
    if let Some((path, place)) = crate::python::place_in(text) {
        return vec![(path, Click::File(place))];
    }
    if let Some((shown, place)) = crate::languages::place_in(text) {
        return vec![(shown, Click::File(place))];
    }
    if let Some(place) = error_place(text) {
        return vec![file(&place)];
    }
    let full = |path: &str| full_unix(path) || path.get(1..3).is_some_and(|rest| rest == ":\\" || rest == ":/") && path.as_bytes()[0].is_ascii_alphabetic();
    // A line that is just a path, which can have spaces (open_place finds out where it ends).
    let line = text.trim();
    let line = line.strip_prefix("Directory: ").unwrap_or(line);
    if full(line) && !line[2..].contains(':') {
        return vec![file(line)];
    }
    let (mut found, mut rest) = (Vec::new(), text);
    while let Some(start) = rest.find(|c: char| !c.is_whitespace()) {
        rest = &rest[start..];
        let mut end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let word = &rest[..end];
        let inside = word.trim_start_matches(|c: char| "`'\"([<*".contains(c));
        let skipped = word.len() - inside.len();
        // Between ( ) or quotes a path can have spaces too: hello v0.1.0 (C:\\Users\\Some One\\hello)
        let close = rest[..skipped].chars().last().map(|open| if open == '(' { ')' } else { open });
        if full(inside) && let Some(length) = close.and_then(|close| rest[skipped..].find(close)) {
            found.push(file(&rest[skipped..skipped + length]));
            end = skipped + length;
        } else if let Some(link) = link_in(word) {
            found.push((link.clone(), Click::Link(link)));
        } else {
            let name = inside.trim_matches(|c: char| "`'\"()[]<>,;!?*".contains(c)).trim_end_matches(['.', ':']);
            if looks_like_path(name) {
                found.push(file(name));
            }
        }
        rest = &rest[end..];
    }
    found
}

/// The column of a list with only names.
const PLAIN: usize = usize::MAX - 1;

/// In the list ls shows, every line is a file or folder. `folder` is the listed one, `column` where the names start.
fn listed_name<'a>(text: &'a str, (folder, column): &(String, usize)) -> Option<(&'a str, Click)> {
    if *column == PLAIN {
        return Some((text, Click::File(if folder == "." { text.to_string() } else { format!("{}/{text}", folder.trim_end_matches('/')) }))).filter(|_| !text.trim().is_empty());
    }
    let mode = text.split(' ').next().filter(|mode| mode.len() >= 5 && mode.chars().all(|c| "darhsl-".contains(c)))?;
    let name = text.get(*column..).filter(|name| !mode.is_empty() && !name.trim().is_empty())?;
    Some((name, Click::File(format!("{}\\{}", folder.trim_end_matches('\\'), name.trim()))))
}

/// A full path on Linux or macOS: /home/you/hello. (Two / at least: /rust is a command.)
fn full_unix(path: &str) -> bool {
    !WINDOWS && path.starts_with('/') && !path.starts_with("//") && path[1..].contains('/')
}

/// The folder a typed `ls` or `ls FOLDER` shows on Linux and macOS, where each line is just a name.
fn plain_ls(line: &str) -> Option<String> {
    let folder = line.trim_start_matches("> ").trim().strip_prefix("ls").filter(|_| !WINDOWS)?;
    match folder.strip_prefix(' ') {
        None if folder.is_empty() => Some(".".into()),
        Some(folder) if !folder.contains([' ', '*', '-', '$', '|', '>', ';']) => Some(folder.to_string()),
        _ => None,
    }
}

fn looks_like_path(word: &str) -> bool {
    // A web link, too short, or on another computer (that would send it your Windows login).
    if word.contains("://") || word.len() < 3 || word.starts_with("\\\\") || word.starts_with("//") {
        return false;
    }
    let path = word.trim_end_matches(|c: char| c.is_ascii_digit() || c == ':'); // main.rs:4:20 -> main.rs
    let name = path.rsplit(['\\', '/']).next().unwrap_or("");
    let has_folder = path.contains(['\\', '/']);
    match name.rsplit_once('.') {
        // A name with an ending: in a folder (src/lib.rs), or a usual Rust project file (main.rs).
        Some((stem, ending))
            if !stem.is_empty()
                && (1..=5).contains(&ending.len())
                && ending.chars().all(|c| c.is_ascii_alphanumeric())
                && !ending.chars().all(|c| c.is_ascii_digit()) =>
        {
            has_folder || ["rs", "toml", "md", "txt", "json", "lock", "html", "css", "js", "py", "csv", "log", "yml", "yaml", "ini", "bat", "ps1", "svg", "png", "jpg", "zip", "exe"].contains(&ending)
        }
        // A folder: only full ones, like C:\\Users\\you\\hello or ~\\rust-practice.
        _ => {
            let b = path.as_bytes();
            (b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/')) || path.starts_with("~\\") || path.starts_with("~/") || full_unix(path)
                || (path.ends_with(['\\', '/']) && b[0].is_ascii_alphanumeric()) // src/
        }
    }
}

/// Splits the spans so `place` is underlined and blue: it shows the line can be clicked.
fn underline(spans: Vec<Span<'static>>, place: &str) -> Vec<Span<'static>> {
    let mut out = Vec::new();
    let mut done = false;
    for span in spans {
        match span.content.find(place) {
            Some(at) if !done => {
                let text = span.content.to_string();
                out.push(Span::styled(text[..at].to_string(), span.style));
                out.push(Span::styled(place.to_string(), span.style.fg(BLUE).underlined()));
                out.push(Span::styled(text[at + place.len()..].to_string(), span.style));
                done = true;
            }
            _ => out.push(span),
        }
    }
    out
}

impl App {
    pub(crate) fn draw(&mut self, frame: &mut Frame) {
        self.clickable.clear(); // filled again below, as each clickable thing is drawn
        let list = self.suggestions();
        let list_height = list.len().min(LIST_ROWS);
        // The model/effort picker: a title row and one row per choice.
        let picker_height = self.picker.as_ref().map_or(0, |picker| picker.pick.rows().len() + 1);
        // Claude's question card: borders, the question, a gap, each choice (and its words), "something else", hints.
        // Claude's change card: borders, what, where, gap, the change, gap, question, 3 choices, gap, hints.
        let change = self.approval.as_mut().map(|a| a.show_page(frame.area().width.saturating_sub(6).max(10) as usize)).unwrap_or_default();
        let approval_height = if self.approval.is_some() { 12 + change.len() } else { 0 };
        let question_height = self.question.as_ref().map_or(0, |card| {
            // 2 borders + question + gap + "something else" + gap + hints = 7, plus the choices, and the pages and a gap.
            7 + if card.pages.len() > 1 { 2 } else { 0 } + card.now().options.iter().map(|(_, about)| if about.is_empty() { 1 } else { 2 }).sum::<usize>()
        });
        // Hide the header on short windows so the output still has room.
        let header_height = if frame.area().height >= 16 { 4 } else { 0 };
        // Long input wraps onto more rows (up to 8, then it scrolls), so you always see what you type.
        let text_width = frame.area().width.saturating_sub(2).max(1) as usize; // "› " takes 2 columns
        let typed_rows = input_rows(&self.input, text_width);
        let cursor_row = typed_rows.iter().rposition(|(start, _)| *start <= self.cursor).unwrap_or(0);
        let input_rows = if self.search.is_some() { 1 } else { typed_rows.len().min(8) };
        let first_row = (cursor_row + 1).saturating_sub(input_rows); // keep the cursor's row in view
        self.input_wrap = (first_row, text_width);
        let [header, output, popup, rule_top, input, rule_bottom, mode] = Layout::vertical([
            Length(header_height),
            Min(1),
            Length((list_height + picker_height + question_height + approval_height) as u16),
            Length(1),
            Length(input_rows as u16),
            Length(1),
            Length(1),
        ])
        .areas(frame.area());

        // Header: three short info lines.
        let cwd = std::env::current_dir().map(|p| p.display().to_string()).unwrap_or_default();
        // What Claude used since Velora was opened: it starts at 0 every time.
        let spent = if crate::plan::ready() {
            format!(" · {} tokens · {} since opening", short_number(self.spent.0), money(self.spent.1))
        } else if crate::codex::ready() {
            format!(" · {} tokens since opening", short_number(self.spent.0)) // ChatGPT has no price per answer
        } else {
            String::new()
        };
        let head = vec![
            Line::from(vec![
                Span::from("Velora Terminal").fg(TEXT).bold(),
                Span::from(concat!(" v", env!("CARGO_PKG_VERSION"))).fg(DIM),
            ]),
            Line::from(format!("{} · {} mode{spent}", self.language_version(), self.mode.name())).fg(DIM),
            Line::from(cwd.clone()).fg(DIM),
        ];
        // The logo picture goes in the empty corner on the left (main.rs draws it after the frame).
        self.logo_at = (header_height > 0).then_some((header.x, header.y));
        let text = Rect { x: header.x + self.logo_columns, width: header.width.saturating_sub(self.logo_columns), ..header };
        frame.render_widget(Paragraph::new(head), text);
        if header_height > 0 {
            let folder = Rect { y: text.y + 2, width: Span::from(cwd.as_str()).width() as u16, height: 1, ..text };
            self.clickable.push((folder.intersection(text), Click::File(cwd))); // click: see it in File Explorer
        }
        if any_ai() && header_height > 0 {
            let name = Rect { x: text.x + self.language_version().chars().count() as u16 + 3, y: text.y + 1, width: 11, height: 1 };
            self.clickable.push((name.intersection(text), Click::Mode)); // the mode's name up here too
        }

        // An agent's page: who it is at the top, then its own chat in place of yours.
        let viewed = self.viewed().map(|agent| agent.title());
        let on_page = viewed.is_some();
        let output = Rect { y: output.y + if on_page { 2.min(output.height - 1) } else { 0 }, height: if on_page { output.height.saturating_sub(2).max(1) } else { output.height }, ..output };
        if let Some(title) = viewed {
            let row = Rect { y: output.y.saturating_sub(2), height: 1, ..output };
            frame.render_widget(title, row);
            self.clickable.push((Rect { width: 14.min(row.width), ..row }, Click::Agent(None)));
        }
        let shown_lines = self.viewed().map_or(&self.lines, |agent| &agent.log);

        // Output, styled like Claude Code: commands on a gray band, their output under a "└".
        let width = output.width as usize;
        let mut rows: Vec<Line<'static>> = Vec::new();
        let mut first_output = on_page; // the next output line is the first one after a command
        let mut in_code = false; // inside a ``` code block of Claude's answer
        let mut click_rows = Vec::new(); // (row, what a click does): commands you ran
        let mut problem = Vec::new(); // the error lines of the block being drawn
        let commands = crate::commands::clickable(self.language);
        let mut listing: Option<(String, usize)> = None; // the folder ls is showing, and the column of its names
        let mut words = Vec::new(); // (its rows, text, click): commands, links and files in a line
        let mut before = Color::Reset; // the colour of the line above
        for (text, color) in shown_lines {
            if on_page && *color == ANSWER && before != ANSWER && !rows.is_empty() {
                rows.push(Line::from(""));
                first_output = true; // each message of an agent gets its own "●"
            }
            let above = std::mem::replace(&mut before, *color);
            if is_problem(text, *color) {
                problem.push(text.clone());
            } else {
                end_problem(&mut rows, &mut click_rows, &mut problem);
            }
            if text.starts_with("  ↑ Velora v") {
                click_rows.push((rows.len(), Click::Update));
            }
            if *color == ACCENT && text.starts_with(['◆', '◇']) {
                match self.agent_in(text) {
                    Some(agent) => click_rows.push((rows.len(), Click::Agent(Some(agent)))),
                    None if text.starts_with('◆') => click_rows.push((rows.len(), Click::Run("agents".into()))),
                    None => {}
                }
            }
            if text.starts_with("  ← Changed ") {
                click_rows.push((rows.len(), Click::Undo));
            }
            if *color == WORK {
                // What an agent does: "● Read one.rs", and what comes out goes under it.
                let start = rows.len();
                if above != WORK && start > 0 {
                    rows.push(Line::from(""));
                }
                let found = places_in(text);
                push_places(&mut rows, text, width, Span::from(if above == WORK { "  " } else { "● " }).fg(BLUE), "  ", Style::new().fg(TEXT).bold(), (0, Style::new()), &found);
                words.extend(found.into_iter().map(|(place, click)| (start..rows.len(), place, click)));
                (first_output, in_code) = (true, false);
            } else if let Some(command) = text.strip_prefix("> ").filter(|_| [Color::White, Color::Gray].contains(color)) {
                if !rows.is_empty() {
                    rows.push(Line::from("")); // a gap between one command and the next
                }
                // A command runs again. Old questions, Python code and PowerShell lines are only typed again.
                let again = (*color != Color::Gray).then(|| crate::commands::click_on(command, &commands, true)).flatten();
                if !on_page {
                    click_rows.push((rows.len(), again.unwrap_or(Click::Command(command.to_string()))));
                }
                let style = Style::new().fg(Color::White).bg(COMMAND_BG).bold();
                // Pasted code has more lines. The first ones are enough to know which code it was.
                let count = command.split('\n').count();
                let shown = if count > 12 && !on_page { 10 } else { count };
                for (i, line) in command.split('\n').take(shown).enumerate() {
                    push_wrapped(&mut rows, line, width, Span::styled(if i == 0 { "› " } else { "  " }, style), "  ", style, (0, style));
                }
                if count > shown {
                    push_wrapped(&mut rows, &format!("… and {} more lines", count - shown), width, Span::styled("  ", style), "  ", style.fg(DIM), (0, Style::new()));
                }
                first_output = true;
                in_code = false;
                listing = plain_ls(text).map(|folder| (folder, PLAIN));
            } else if *color == ANSWER {
                // Claude's answer, like Claude Code: "● " before the first line, the rest indented.
                if text.trim_start().starts_with("```") {
                    in_code = !in_code; // a fence starts or ends a code block; the fence itself isn't shown
                    continue;
                }
                let mut spans = if in_code { vec![Span::styled(format!("  {text}"), Style::new().fg(CODE))] } else { markdown(text) };
                // A link, file, folder or command it names can be clicked.
                let mut found = places_in(text);
                found.extend(crate::commands::clicks_in_answer(text, in_code, &commands));
                found.iter().for_each(|(command, _)| spans = underline(std::mem::take(&mut spans), command));
                let lead = if first_output { Span::from("● ").fg(TEXT) } else { Span::from("  ") };
                let start = rows.len();
                push_spans(&mut rows, spans, width, lead, "  ");
                words.extend(found.into_iter().map(|(command, click)| (start..rows.len(), command, click)));
                first_output = false;
            } else if text.starts_with("* ") {
                push_wrapped(&mut rows, text, width, Span::from(""), "", Style::new().fg(DIM), (0, Style::new()));
            } else if *color == ERROR {
                // Errors (unknown command, failed build): a red bar and red text.
                let start = rows.len();
                let found = places_in(text);
                push_places(&mut rows, text, width, Span::from("▎ ").fg(ERROR), "  ", Style::new().fg(ERROR), (0, Style::new()), &found);
                words.extend(found.into_iter().map(|(place, click)| (start..rows.len(), place, click)));
            } else if text.starts_with("◇ ") {
                // Whose answer this is, or what one AI says to the other: "◇ Claude → Codex: …", in the colour of who says it.
                let colour = ai_colour(if text.starts_with("◇ Codex") { Ai::Codex } else { Ai::Claude });
                let name = text.split_once(':').map_or(text.as_str(), |(name, _)| name).chars().count();
                push_places(&mut rows, text, width, Span::from("▎ ").fg(colour), "  ", Style::new().fg(TEXT), (name, Style::new().fg(colour).bold()), &[]);
            } else if *color == ACCENT {
                // Notices from Velora itself (welcome, mode changes) get Claude's salmon bar.
                let start = rows.len();
                let found = places_in(text); // e.g. the link to Claude's plans
                push_places(&mut rows, text, width, Span::from("▎ ").fg(ACCENT), "  ", Style::new().fg(TEXT), (0, Style::new()), &found);
                words.extend(found.into_iter().map(|(place, click)| (start..rows.len(), place, click)));
            } else {
                let lead = if first_output { "  └ " } else { "    " };
                let (style, head) = output_style(text, *color);
                let start = rows.len();
                // What ls shows: "Directory: C:\\x", then a line with "Mode … Name", then the files.
                if let Some(folder) = text.trim().strip_prefix("Directory: ") {
                    listing = Some((folder.to_string(), usize::MAX));
                } else if let Some((_, column)) = listing.as_mut().filter(|_| text.starts_with("Mode ") && text.trim_end().ends_with(" Name")) {
                    *column = text.trim_end().len() - 4;
                }
                if let Some((name, click)) = listing.as_ref().and_then(|listing| listed_name(text, listing)) {
                    let spans = vec![Span::styled(text[..text.len() - name.len()].to_string(), style), Span::from(name.trim_end().to_string()).fg(BLUE).underlined()];
                    push_spans(&mut rows, spans, width, Span::from(lead).fg(DIM), "    ");
                    words.push((start..rows.len(), format!(" {}", name.trim_end()), click)); // (the space: not a letter of the mode)
                } else {
                    let found = places_in(text);
                    push_places(&mut rows, text, width, Span::from(lead).fg(DIM), "    ", style, head, &found);
                    words.extend(found.into_iter().map(|(place, click)| (start..rows.len(), place, click)));
                }
                if *color == BLUE && text.starts_with("  ") && crate::commands::is_help(text) {
                    words.extend(crate::commands::clicks_in_help(text, &commands).into_iter().map(|(command, click)| (start..rows.len(), command, click)));
                }
                first_output = false;
            }
        }

        end_problem(&mut rows, &mut click_rows, &mut problem);

        // While an AI works: "✻ Pondering… (12s · ↓ 340 tokens)" and a tip under it. Both work? Then each has its own, in its own colour.
        let both = self.both_work();
        let look = |ai: Ai| if !both { (ACCENT, SHIMMER) } else if ai == Ai::Claude { (CLAUDE, SHIMMER) } else { (CODEX, TEXT) };
        if self.asking && !on_page {
            let who = if both { format!("{} · ", self.asked.name()) } else { String::new() };
            rows.push(Line::from(""));
            rows.push(thinking(&who, look(self.asked), self.ai_started.elapsed(), self.tokens.total(), self.history.len()));
            rows.push(Line::from(format!("  └  Tip: {}", TIPS[self.history.len() % TIPS.len()])).fg(DIM));
            click_rows.extend(self.agents.names().enumerate().map(|(i, name)| (rows.len() + 2 + i, Click::Agent(Some(name.into())))));
            rows.extend(self.agents.lines(width, look(self.asked).0));
        }
        if let Some(other) = self.other.as_ref().filter(|other| other.asking && !on_page) {
            rows.push(Line::from(""));
            rows.push(thinking(&format!("{} · ", other.asked.name()), look(other.asked), other.ai_started.elapsed(), other.tokens.total(), self.history.len() + 5));
            click_rows.extend(other.agents.names().enumerate().map(|(i, name)| (rows.len() + 2 + i, Click::Agent(Some(name.into())))));
            rows.extend(other.agents.lines(width, look(other.asked).0));
        }
        let (waiting, clicks) = self.waiting_messages.lines(self.asking.then(|| self.waiting_messages.next_for().unwrap_or(self.asked)), width);
        if !on_page {
            words.extend(clicks.into_iter().map(|(i, word, click)| (rows.len() + i..rows.len() + i + 1, word.to_string(), click)));
            rows.extend(waiting);
        }

        // Show the newest rows, or older ones when scrolled up. `scroll` counts rows from the bottom.
        let visible = output.height as usize;
        let max_top = rows.len().saturating_sub(visible);
        self.scroll = self.scroll.min(max_top);
        let top = max_top - self.scroll; // safe: scroll <= max_top
        // Where those are now.
        for (lines, command, click) in words {
            // Cut over two rows? Then all of its line can be clicked.
            if !lines.clone().any(|row| rows[row].to_string().contains(&command)) {
                click_rows.extend(lines.map(|row| (row, click.clone())));
                continue;
            }
            for row in lines.filter(|row| (top..top + visible).contains(row)) {
                let line = rows[row].to_string();
                if let Some(at) = line.find(&command) {
                    let (x, wide) = (Span::from(&line[..at]).width() as u16, Span::from(command.as_str()).width() as u16);
                    let area = Rect { x: output.x + x, y: output.y + (row - top) as u16, width: wide, height: 1 };
                    self.clickable.push((area.intersection(output), click));
                    break;
                }
            }
        }
        let body = if rows.is_empty() {
            Paragraph::new(Line::from("Nothing here yet. Try help or run").fg(DIM).italic())
        } else {
            Paragraph::new(rows).scroll((top.min(u16::MAX as usize) as u16, 0))
        };
        frame.render_widget(body, output);
        // Whole rows: commands you ran, and "Ask AI about this".
        for (row, click) in click_rows {
            if (top..top + visible).contains(&row) {
                let y = output.y + (row - top) as u16;
                self.clickable.push((Rect { y, height: 1, ..output }, click));
            }
        }
        // For 3 seconds after copying: "copied 3 chars", like Claude Code.
        if let Some((count, _)) = self.copied.filter(|(_, when)| when.elapsed().as_secs() < 3) {
            let last_row = Rect { y: output.bottom().saturating_sub(1), height: 1.min(output.height), ..output };
            let note = format!("copied {count} char{}  ", if count == 1 { "" } else { "s" });
            frame.render_widget(Line::from(note).fg(BLUE).right_aligned(), last_row);
        }

        // Command list: a window of rows that follows the selection.
        let selected = self.selected.min(list.len().saturating_sub(1));
        let first = selected.saturating_sub(list_height.saturating_sub(1));
        let typed = self.input.trim().trim_start_matches('/');
        let mut list_lines = Vec::new();
        for (k, (i, (name, args, about))) in list.iter().enumerate().skip(first).take(list_height).enumerate() {
            self.clickable.push((Rect { y: popup.y + k as u16, height: 1, ..popup }, Click::ListRow(i)));
            let picked = i == selected;
            // A close spelling, not a real match: say so (Tab picks it).
            let label = if name.starts_with(typed) { "" } else { "   did you mean?" };
            let mut rest = format!(" {}", crate::commands::fill_in(args));
            if self.language != Mode::Rust {
                // A few words with each: there are many, and most are new to you.
                rest = format!("{rest:<width$}  {about}", width = 32usize.saturating_sub(name.len()));
            }
            list_lines.push(Line::from(vec![
                Span::from(if picked { "  › " } else { "    " }).fg(BLUE),
                Span::styled(*name, row_style(picked, BLUE)),
                Span::from(rest).fg(DIM),
                Span::from(label).fg(DIM).italic(),
            ]));
        }
        frame.render_widget(Paragraph::new(list_lines), popup);
        // The list's own scrollbar on the right when it has more rows than fit; the wheel moves it.
        let list_rect = Rect { height: list_height as u16, ..popup };
        self.list_area = (!list.is_empty() && self.picker.is_none()).then_some(list_rect);
        if list.len() > list_height {
            use ratatui::widgets::{Scrollbar, ScrollbarOrientation, ScrollbarState};
            let mut state = ScrollbarState::new(list.len() - list_height + 1).position(first);
            let bar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .begin_symbol(None)
                .end_symbol(None)
                .track_symbol(Some("│"))
                .track_style(Style::new().fg(DIM))
                .thumb_symbol("┃")
                .thumb_style(Style::new().fg(BLUE));
            frame.render_stateful_widget(bar, list_rect, &mut state);
        }

        // The picker, in the same colours as the command list (and Claude Code's /model list).
        if let Some(picker) = &self.picker {
            let step = if picker.question.is_some() && picker.pick != Pick::Who { if picker.pick == Pick::Effort { " (2 of 2)" } else { " (1 of 2)" } } else { "" };
            let title = match picker.pick {
                Pick::Who => "Who should answer?",
                Pick::Model => "Pick a Claude model",
                Pick::OtherModel => "Pick an older Claude model",
                Pick::ChatGpt => "Pick a ChatGPT model",
                Pick::Effort => "Pick how hard it thinks",
            };
            let choices = picker.pick.rows();
            let mut lines = vec![Line::from(vec![Span::from(format!("  {title}")).fg(TEXT).bold(), Span::from(step).fg(DIM)])];
            for (i, (name, about)) in choices.iter().enumerate() {
                let row = Rect { y: popup.y + 1 + i as u16, height: 1, ..popup };
                self.clickable.retain(|(_, click)| !matches!(click, Click::ListRow(_))); // the picker covers the list
                self.clickable.push((row, Click::PickerRow(i)));
                let picked = i == picker.selected;
                let locked = crate::plan::locked(name); // grey: this plan can't use it
                let about = if picker.pick == Pick::Effort { about.as_str() } else { "" }; // a model is just its name
                // Who should answer: each one in its own colour.
                let own = match picker.pick {
                    Pick::Who if i < 2 => Some(ai_colour([Ai::Claude, Ai::Codex][i])),
                    _ => None,
                };
                let colour = own.unwrap_or(BLUE);
                let style = if locked { Style::new().fg(GREY) } else { row_style(picked, colour).fg(if picked { colour } else { own.unwrap_or(TEXT) }) };
                lines.push(Line::from(vec![
                    Span::from(if picked { "  › " } else { "    " }).fg(BLUE),
                    Span::from(format!("{:<4}{name:<14}", format!("{}.", i + 1))).style(style),
                    Span::from(about).fg(if picked { colour } else { DIM }),
                ]));
            }
            frame.render_widget(Paragraph::new(lines), popup);
        }

        // Claude's question card, drawn like Claude Code's: a rounded box, ❯ on the chosen row.
        if let Some(Card { pages, page }) = &self.question {
            let (question, last) = (&pages[*page], pages.len() - 1);
            let card = Rect { y: popup.y + popup.height - question_height as u16, height: question_height as u16, ..popup };
            let mut lines = Vec::new();
            if last > 0 {
                // The pages: " ✓ 1   2   3   (page 2 of 3)". Click one to go there.
                let mut spans = vec![Span::from(" ")];
                for (i, one) in pages.iter().enumerate() {
                    let text = format!("{} {} ", if one.answer.is_some() { "✓" } else { " " }, i + 1);
                    self.clickable.push((Rect { x: card.x + 2 + 4 * i as u16, y: card.y + 1, width: 4, height: 1 }.intersection(card), Click::QuestionPage(i)));
                    spans.push(if i == *page { Span::from(text).fg(BLUE).bold() } else { Span::from(text).fg(DIM) });
                }
                spans.push(Span::from(format!("  page {} of {}", page + 1, last + 1)).fg(DIM));
                lines.extend([Line::from(spans), Line::from("")]);
            }
            lines.extend([Line::from(format!(" {}", question.text)).fg(TEXT).bold(), Line::from("")]);
            // Your own answer is typed right on the last row.
            let own = if question.selected == question.options.len() { format!("{}▏", question.typed) } else { question.typed.clone() };
            let own = if question.typed.is_empty() { "Type something else" } else { own.as_str() };
            let rows = question.options.iter().map(|(label, about)| (label.as_str(), about.as_str())).chain([(own, "")]);
            for (i, (label, about)) in rows.enumerate() {
                let picked = i == question.selected;
                let row = Rect { y: card.y + 1 + lines.len() as u16, height: 1 + u16::from(!about.is_empty()), ..card };
                self.clickable.push((row, Click::QuestionRow(i)));
                let row = format!("{}{}. {label}", if picked { " ❯ " } else { "   " }, i + 1);
                lines.push(Line::styled(row, row_style(picked, BLUE)));
                if !about.is_empty() {
                    lines.push(Line::from(format!("      {about}")).fg(DIM));
                }
            }
            lines.extend([Line::from(""), Line::from(format!(" Enter to select · ↑/↓ to navigate · {}1-9 to pick · Esc to close", if last > 0 { "←/→ other page · " } else { "" })).fg(DIM)]);
            let block = ratatui::widgets::Block::bordered()
                .border_type(ratatui::widgets::BorderType::Rounded)
                .border_style(Style::new().fg(DIM))
                .title(Span::from(format!(" {} asks ", self.asked.name())).fg(ACCENT).bold());
            frame.render_widget(ratatui::widgets::Clear, card);
            frame.render_widget(Paragraph::new(lines).block(block), card);
        }

        // Claude wants to change a file: show the change, and Yes / Yes to all / No.
        if let Some(approval) = &self.approval {
            let height = approval_height as u16;
            let card = Rect { y: popup.y + popup.height - question_height as u16 - height, height, ..popup };
            let (what, target) = approval.title();
            let mut title = vec![Span::from(format!(" {what}")).fg(TEXT).bold()];
            if approval.pages > 1 {
                // On the right: "1  2  3   page 1 of 3", at most 5 numbers around this page. Click one to go there.
                let (page, count) = (approval.page, approval.pages);
                let first = page.saturating_sub(2).min(count.saturating_sub(5));
                let numbers: Vec<String> = (first..count.min(first + 5)).map(|i| format!(" {} ", i + 1)).collect();
                let end = format!("  page {} of {count} ", page + 1);
                let size = numbers.concat().len() + end.len();
                let space = (card.width as usize).saturating_sub(2 + title[0].width() + size);
                title.push(Span::from(" ".repeat(space)));
                let mut x = card.x as usize + 1 + title[0].width() + space;
                for (i, number) in (first..).zip(numbers) {
                    let area = Rect { x: x as u16, y: card.y + 1, width: number.len() as u16, height: 1 };
                    self.clickable.push((area.intersection(card), Click::ApprovalPage(i)));
                    x += number.len();
                    title.push(if i == page { Span::from(number).fg(BLUE).bold() } else { Span::from(number).fg(DIM) });
                }
                title.push(Span::from(end).fg(DIM));
            }
            let mut lines = vec![Line::from(title), Line::from(format!(" {target}")).fg(DIM), Line::from("")];
            lines.extend(change.into_iter().map(|(text, color)| Line::from(format!("   {text}")).fg(color)));
            lines.extend([Line::from(""), Line::from(" Do you want to make this change?").fg(TEXT)]);
            for (i, label) in crate::approve::OPTIONS.iter().enumerate() {
                let picked = i == approval.selected;
                self.clickable.push((Rect { y: card.y + 1 + lines.len() as u16, height: 1, ..card }, Click::ApprovalRow(i)));
                let row = format!("{}{}. {label}", if picked { " ❯ " } else { "   " }, i + 1);
                lines.push(Line::styled(row, row_style(picked, BLUE)));
            }
            lines.extend([Line::from(""), Line::from(format!(" Enter to select · ↑/↓ to navigate · {}1-3 to pick · Esc to say no", if approval.pages > 1 { "←/→ other page · " } else { "" })).fg(DIM)]);
            let block = ratatui::widgets::Block::bordered()
                .border_type(ratatui::widgets::BorderType::Rounded)
                .border_style(Style::new().fg(DIM))
                .title(Span::from(format!(" {} wants to make a change ", self.who_asks())).fg(ACCENT).bold());
            frame.render_widget(ratatui::widgets::Clear, card);
            frame.render_widget(Paragraph::new(lines).block(block), card);
        }

        // Thin lines above and below the input row, like Claude Code. The top one
        // also says when list rows or output rows are hidden.
        let rule = Line::from("─".repeat(frame.area().width as usize)).fg(Color::DarkGray);
        frame.render_widget(rule.clone(), rule_top);
        frame.render_widget(rule, rule_bottom);
        let hidden_below = list.len() - first - list_height; // safe: first + list_height <= list.len()
        let note = if first > 0 || hidden_below > 0 {
            format!(" ↑ {first} more · ↓ {hidden_below} more ")
        } else if self.scroll > 0 {
            format!(" ↑ {top} more · ↓ {} newer (PgDn) ", self.scroll)
        } else {
            String::new()
        };
        frame.render_widget(Line::from(note).fg(DIM).right_aligned(), rule_top);

        // Input row, with the cursor where the user is editing.
        // After Ctrl+A the whole input is selected.
        let input_style = if self.input_selected { Style::new().fg(ON_BLUE).bg(BLUE) } else { Style::new().fg(TEXT) };
        let prompt = match &self.search {
            // Ctrl+R: "search: car → cargo run"
            Some((query, skip)) => {
                let found = crate::find_in_history(&self.history, query, *skip).map_or("(no match)", |line| line.as_str());
                vec![Line::from(vec![
                    Span::from("search: ").fg(ACCENT),
                    Span::from(query.as_str()).fg(TEXT),
                    Span::from(" → ").fg(DIM),
                    Span::from(found).fg(BLUE),
                    Span::from("   Enter take it · Ctrl+R older · Esc cancel").fg(DIM),
                ])]
            }
            // The first row starts with "› ", the others line up under it.
            None => (typed_rows.iter().enumerate().skip(first_row).take(input_rows))
                .map(|(row, (_, piece))| Line::from(vec![Span::from(if row == 0 { "› " } else { "  " }).fg(TEXT), Span::styled(piece.as_str(), input_style)]))
                .collect(),
        };
        frame.render_widget(Paragraph::new(prompt), input);
        self.clickable.push((input, Click::Input));
        let row = cursor_row.saturating_sub(first_row) as u16;
        let cursor_x = input.x + 2 + (self.cursor - typed_rows[cursor_row].0) as u16;
        // Keep the cursor on screen, even on a very narrow window.
        self.cursor_spot = (cursor_x.min(input.right().saturating_sub(1)), input.y + row.min(input.height.saturating_sub(1)));
        frame.set_cursor_position(self.cursor_spot);

        // Mode line. Esc twice stops what is busy.
        let mut spans = vec![
            Span::from(format!("  ▸▸ {} mode", self.mode.name())).fg(match self.mode {
                Mode::Rust => RUST,
                Mode::Codex => BLUE,
                Mode::Python => SKY,
                Mode::JavaScript => Color::Rgb(214, 178, 60),
                Mode::Java => Color::Rgb(72, 187, 170),
                Mode::CSharp => Color::Rgb(126, 190, 92),
                Mode::Cpp => Color::Rgb(224, 130, 180),
                Mode::Claude => ACCENT,
            }),
            // The model and effort ask uses.
            Span::from(format!(
                "{}{}",
                if crate::ask::is_on("fast") { " · fast" } else { "" },
                if crate::ask::is_on("ultracode") { " · ultracode" } else { "" },
            ))
            .fg(DIM),
        ];
        if self.approval.is_some() {
            spans.push(Span::from(format!("  · {} wants to make a change", self.who_asks())).fg(ACCENT));
        } else if self.question.is_some() {
            spans.push(Span::from(format!("  · {} is asking you something", self.asked.name())).fg(ACCENT));
        } else if self.picker.is_some() {
            spans.push(Span::from("  · ↑/↓ choose · Enter confirm · Esc cancel").fg(DIM));
        } else if self.asking || self.running.is_some() {
            if self.asking {
                if self.both_work() {
                    spans.push(Span::from("  ● asking ").fg(TEXT));
                    spans.push(Span::from("Claude").fg(CLAUDE).bold());
                    spans.push(Span::from(" and ").fg(TEXT));
                    spans.push(Span::from("Codex").fg(CODEX).bold());
                } else {
                    spans.push(Span::from(format!("  ● asking {}…", self.asked.name())).fg(ACCENT).bold());
                }
            }
            if self.running.is_some() {
                spans.push(Span::from("  ● running…").fg(ACCENT).bold());
            }
            let input = if self.running.is_some() {
                "type to send input · "
            } else if self.mode.is_ai() && !self.waiting_messages.is_empty() {
                "Enter sends the first one now · "
            } else {
                ""
            };
            spans.push(Span::from(format!(" ({input}Esc {} to stop)", if self.esc_once() { "again" } else { "twice" })).fg(DIM));
        } else if !list.is_empty() {
            spans.push(Span::from("  · ↑/↓ pick · Enter fill in · click to run · Esc close").fg(DIM));
        } else if self.mode.is_ai() {
            spans.push(Span::from(format!("  · just type to talk to {}", self.ai().name())).fg(DIM));
        } else {
            spans.push(Span::from("  · Tab commands · ↑/↓ history").fg(DIM));
        }
        let mut left = Line::from(spans);
        let name = Rect { width: self.mode.name().len() as u16 + 10, height: 1, ..mode }; // "  ▸▸ claude mode"
        self.clickable.push((name.intersection(mode), Click::Mode));
        // On the right, like Claude Code: "● high · Haiku 5.5" (○ low, ◐ medium, ● higher).
        // You have both AIs: "● high · Haiku 5.5 · GPT-6-Luna", if there's room.
        // Only what you have: no Codex, no ChatGPT model; no Claude, no Claude model; neither, nothing at all.
        if !self.effort_and_models(false).is_empty() {
            let width = |parts: &[(String, crate::ask::Pick, Color)]| parts.iter().map(|(text, _, _)| Span::from(text.as_str()).width() + 3).sum::<usize>() - 1;
            let mut parts = self.effort_and_models(self.can_pick_who() || self.both_work());
            // A narrow window: the "Esc twice" hint makes room first, then the second model.
            if left.width() + width(&parts) > mode.width as usize {
                if self.both_work() && self.running.is_none() {
                    left.spans.pop();
                }
                if left.width() + width(&parts) > mode.width as usize {
                    parts = self.effort_and_models(false);
                }
            }
            let mut x = mode.right().saturating_sub(width(&parts) as u16).max(mode.x);
            let mut spans = Vec::new();
            for (text, pick, colour) in parts {
                if !spans.is_empty() {
                    spans.push(Span::from(" · ").fg(DIM));
                }
                let wide = Span::from(text.as_str()).width() as u16;
                self.clickable.push((Rect { x, width: wide, height: 1, ..mode }.intersection(mode), Click::Setting(pick)));
                x += wide + 3;
                spans.push(Span::from(text).fg(colour));
            }
            spans.push(Span::from("  "));
            frame.render_widget(left, mode);
            frame.render_widget(Line::from(spans).right_aligned(), mode);
        } else {
            frame.render_widget(left, mode);
        }

        // Codex is blue, not Claude's salmon: in codex mode, and while it answers or asks you something.
        let busy = self.asking || self.question.is_some() || self.approval.is_some();
        if if self.both_work() && !self.needs_you() { false } else if busy { self.asked == Ai::Codex } else { self.mode == Mode::Codex } {
            codex_blue(frame);
        }
        paint(&self.theme, frame);
    }

    /// Who wants to make a change: the AI, or one of its agents.
    fn who_asks(&self) -> String {
        let agent = self.approval.as_ref().map_or("", |approval| approval.who.as_str());
        if agent.is_empty() { self.asked.name().into() } else { format!("Agent \"{agent}\"") }
    }

    /// What's at the bottom right, each part with the list a click opens: the effort, then one model or both.
    fn effort_and_models(&self, both: bool) -> Vec<(String, crate::ask::Pick, Color)> {
        use crate::ask::Pick;
        let mut who = if both { vec![Ai::Claude, Ai::Codex] } else { vec![self.answering()] };
        who.retain(|ai| if *ai == Ai::Claude { crate::plan::ready() || crate::plan::app() } else { crate::codex::ready() });
        let Some(first) = who.first() else { return Vec::new() };
        let level = self.effort_name(*first);
        let dot = match level.as_str() {
            "low" => "○",
            "medium" => "◐",
            _ => "●",
        };
        let models = who.iter().map(|ai| (self.model_name(*ai), if *ai == Ai::Claude { Pick::Model } else { Pick::ChatGpt }, DIM));
        std::iter::once((format!("{dot} {level}"), Pick::Effort, TEXT)).chain(models).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_cuts_long_lines_and_keeps_empty_ones() {
        assert_eq!(wrap("abcdef", 4), vec!["abcd", "ef"]);
        assert_eq!(wrap("", 4), vec![""]);
        assert_eq!(wrap("abc", 0), vec![""]);
    }

    #[test]
    fn finds_command_names_in_help_lines() {
        assert_eq!(name_length("  new <name>        make a new project"), 12);
        assert_eq!(name_length("Projects:"), 0);
    }

    #[test]
    fn colours_compiler_output_like_rustc() {
        let fg = |text| output_style(text, Color::DarkGray).0.fg;
        assert_eq!(fg("error[E0382]: borrow of moved value: `a`"), Some(Color::LightRed));
        assert_eq!(fg("warning: unused variable"), Some(Color::LightRed));
        assert_eq!(fg(" --> src/main.rs:4:20"), Some(BLUE));
        assert_eq!(fg("  |     ^ value used here after move"), Some(Color::LightRed));
        assert_eq!(fg("  |         - value moved here"), Some(BLUE));
        assert_eq!(fg("  = note: move occurs because `a` has type `String`"), Some(DIM));
        assert_eq!(output_style("4 |     let b = a;", Color::DarkGray).1.0, 3); // the "4 |" gutter
        assert_eq!(fg("   Compiling hello v0.1.0"), Some(DIM));
        assert_eq!(fg("a | b"), Some(DIM)); // a "|" in normal text is no gutter
    }

    #[test]
    fn styles_claude_markdown() {
        let pieces = |line| markdown(line).iter().map(|span| (span.content.to_string(), span.style)).collect::<Vec<_>>();
        let text = Style::new().fg(TEXT);
        assert_eq!(
            pieces("Run **cargo** with `run`."),
            [
                ("Run ".into(), text),
                ("cargo".into(), text.bold()),
                (" with ".into(), text),
                ("run".into(), Style::new().fg(BLUE)),
                (".".into(), text)
            ]
        );
        assert_eq!(pieces("## Ownership"), [("Ownership".into(), text.bold())]);
        assert_eq!(pieces("- a `**` b"), [("- a ".into(), text), ("**".into(), Style::new().fg(BLUE)), (" b".into(), text)]);
        assert_eq!(pieces("#[derive]"), [("#[derive]".into(), text)]); // not a heading
        assert!(pieces("").is_empty());
    }

    #[test]
    fn finds_places_in_errors() {
        let first_file = |text: &str| places_in(text).into_iter().find_map(|(_, click)| if let Click::File(place) = click { Some(place) } else { None });
        assert_eq!(error_place("  --> src/main.rs:4:20"), Some("src/main.rs:4:20".into()));
        assert_eq!(error_place("error[E0382]: borrow of moved value"), None);
        assert_eq!(first_file("Open `src/main.rs` and look at line 4."), Some("src/main.rs".into()));
        assert_eq!(first_file("It's in C:\\Users\\you\\rust-practice\\hello."), Some("C:\\Users\\you\\rust-practice\\hello".into()));
        assert_eq!(first_file("See main.rs:4:20 for it"), Some("main.rs:4:20".into()));
        assert_eq!(first_file("Change Cargo.toml, e.g. add rand"), Some("Cargo.toml".into()));
        assert_eq!(link_in("Read https://doc.rust-lang.org/book."), Some("https://doc.rust-lang.org/book".into()));
        assert_eq!(link_in("[the book](https://doc.rust-lang.org/book)"), Some("https://doc.rust-lang.org/book".into()));
        assert_eq!(link_in("no link here"), None);
        assert_eq!(first_file("   Compiling hello v0.1.0 (C:\\Users\\Some One\\hello)"), Some("C:\\Users\\Some One\\hello".into()));
        assert_eq!(first_file("C:\\Users\\Some One\\hello2"), Some("C:\\Users\\Some One\\hello2".into()));
        assert_eq!(first_file("Look in src/ first"), Some("src/".into()));
        assert_eq!(first_file("\\\\evil\\share\\a.txt"), None);
        assert_eq!(places_in("a.rs, https://a.dev and b.rs").into_iter().map(|(shown, _)| shown).collect::<Vec<_>>(), ["a.rs", "https://a.dev", "b.rs"]);
        if !WINDOWS {
            assert_eq!(first_file("/home/some one/hello2"), Some("/home/some one/hello2".into()));
            assert_eq!(first_file("   Compiling hello v0.1.0 (/Users/some one/hello)"), Some("/Users/some one/hello".into()));
            assert_eq!(first_file("Type /rust or /velora to go back"), None);
            assert_eq!(plain_ls("> ls"), Some(".".into()));
            assert_eq!(plain_ls("> ls src"), Some("src".into()));
            assert_eq!(plain_ls("> ls -la"), None);
            assert_eq!(listed_name("my notes.txt", &("src/".into(), PLAIN)), Some(("my notes.txt", Click::File("src/my notes.txt".into()))));
        }
        let ls = ("C:\\x".to_string(), 50);
        assert_eq!(listed_name("d-----        12/22/2026   7:12 PM                src", &ls), Some(("src", Click::File("C:\\x\\src".into()))));
        assert_eq!(listed_name("-a----        12/22/2026   7:12 PM           1234 my notes.txt", &ls).unwrap().0, "my notes.txt");
        assert_eq!(listed_name("Hello, this is not a line of ls, but it is long enough for it", &ls), None);
        for none in ["Use String::new() and io::stdin().read_line", "v1.9.1 is out", "see https://doc.rust-lang.org/book", "this and/or that", "e.g. self.x", "ab: 12:", "x1:"] {
            assert_eq!(first_file(none), None, "{none}");
        }
    }

    #[test]
    fn errors_get_an_ask_claude_line() {
        let mut app = App::new();
        app.lines.clear();
        app.lines.push(("> cargos".to_string(), Color::White));
        app.lines.push(("x 'cargos' isn't a command.".to_string(), ERROR));
        app.lines.push(("Did you mean cargo?".to_string(), ERROR));
        let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 20)).unwrap();
        terminal.draw(|frame| app.draw(frame)).unwrap();
        let asks: Vec<_> = app.clickable.iter().filter(|(_, c)| matches!(c, Click::AskAbout(_))).collect();
        assert_eq!(asks.len(), 1); // one line for the whole block, not one per error line
        assert_eq!(asks[0].1, Click::AskAbout("x 'cargos' isn't a command.\nDid you mean cargo?".into()));
    }

    #[test]
    fn remembers_what_can_be_clicked() {
        let mut app = App::new();
        app.lines.clear();
        app.lines.push(("> run".to_string(), Color::White));
        let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 20)).unwrap();
        terminal.draw(|frame| app.draw(frame)).unwrap();
        assert!(app.clickable.iter().any(|(_, click)| *click == Click::Run("run".into())));
        assert!(app.clickable.iter().any(|(area, click)| *click == Click::Input && area.y == 17));
    }

    #[test]
    fn shows_the_models_you_can_click() {
        use crate::ask::Pick;
        // The last line of the screen, and what a click on some text in it opens.
        let look = |app: &mut App, wide: u16, text: &str| {
            let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(wide, 30)).unwrap();
            terminal.draw(|frame| app.draw(frame)).unwrap();
            let line: String = (0..wide).map(|x| terminal.backend().buffer()[(x, 29)].symbol().to_string()).collect();
            let at = line.find(text).map(|byte| line[..byte].chars().count() as u16);
            (line, at.and_then(|x| app.clickable.iter().find(|(area, _)| area.contains((x, 29).into())).map(|(_, click)| click.clone())))
        };
        let mut app = App::new();
        app.mode = crate::Mode::Rust;
        app.ai = Ai::Claude; // not the one you picked last
        let claude = app.model_name(Ai::Claude);
        assert_eq!(look(&mut app, 110, &claude).1, Some(Click::Setting(Pick::Model)));
        crate::codex::TEST_READY.set(true);
        let gpt = app.model_name(Ai::Codex);
        assert_eq!(look(&mut app, 110, &claude).1, Some(Click::Setting(Pick::Model)));
        let (line, click) = look(&mut app, 110, &gpt);
        assert_eq!(click, Some(Click::Setting(Pick::ChatGpt)));
        assert!(line.trim_end().ends_with(&format!(" · {claude} · {gpt}")), "{line}");
        let level = app.effort_name(Ai::Claude);
        assert_eq!(look(&mut app, 110, &level).1, Some(Click::Setting(Pick::Effort)));
        assert!(!look(&mut app, 60, &gpt).0.contains(&gpt)); // no room: only the one you'd ask
        // Only what you have shows: (Claude, the free Claude app, Codex) and then Claude's model, ChatGPT's, the effort (the free app says "free" there).
        for (have, show) in [((true, false, true), [true, true, true]), ((true, false, false), [true, false, true]), ((false, false, true), [false, true, true]), ((false, true, false), [true, false, true]), ((false, false, false), [false, false, false])] {
            crate::plan::TEST_READY.set(have.0);
            crate::plan::TEST_APP.set(have.1);
            crate::codex::TEST_READY.set(have.2);
            let line = look(&mut app, 110, "").0;
            assert_eq!([line.contains(&claude), line.contains(&gpt), line.contains(['○', '◐', '●'])], show, "{have:?} {line}");
        }
        // Also in the mode of one that's gone.
        app.mode = crate::Mode::Claude;
        assert!(!look(&mut app, 110, "").0.contains(&claude));
        app.mode = crate::Mode::Rust;
        crate::plan::TEST_READY.set(true);
        crate::codex::TEST_READY.set(true);
        // A click on Claude's model opens Claude's list, also when Codex is the one you picked last.
        app.ai = Ai::Codex;
        app.open_setting(Pick::Model);
        assert_eq!(app.picker.unwrap().pick, Pick::Model);
    }

    // The colour of a cell as SVG wants it ("#rrggbb"), with `default` for the terminal's own colour.
    fn hex(color: Color, default: &str) -> String {
        match color {
            Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
            Color::LightRed => "#f14c4c".into(),
            Color::White => "#ffffff".into(),
            Color::Gray => "#cccccc".into(),
            Color::DarkGray => "#666666".into(),
            Color::Black => "#000000".into(),
            _ => default.into(),
        }
    }

    // Draws the app on a 120x34 test screen and saves it as an SVG picture.
    fn save_preview(app: &mut crate::App, name: &str) {
        let theme = app.theme.clone();
        save_drawing(name, &theme, 0, |frame| app.draw(frame));
    }

    // Draws anything on a 120x34 test screen and saves it as an SVG picture, with the logo `top` pixels down.
    fn save_drawing(name: &str, theme: &str, top: usize, draw: impl FnOnce(&mut Frame)) {
        use ratatui::style::Modifier;
        let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(120, 34)).unwrap();
        terminal.draw(draw).unwrap();
        let buffer = terminal.backend().buffer();
        let (w, h) = (9, 18); // pixels per cell
        let mut svg = format!(
            "<svg xmlns='http://www.w3.org/2000/svg' width='{}' height='{}' font-family='Consolas, monospace' font-size='15'>\n<rect width='100%' height='100%' fill='#0c0c0c'/>\n",
            120 * w,
            34 * h
        );
        for y in 0..34u16 {
            for x in 0..120u16 {
                let cell = &buffer[(x, y)];
                let (px, py) = (x as usize * w, y as usize * h);
                if cell.bg != Color::Reset {
                    svg += &format!("<rect x='{px}' y='{py}' width='{w}' height='{h}' fill='{}'/>\n", hex(cell.bg, "#0c0c0c"));
                }
                let symbol = cell.symbol().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
                // Half blocks (the logo) as exact rectangles, since fonts draw them a little off.
                let half = match symbol.as_str() {
                    "▀" => Some(0),
                    "▄" => Some(h / 2),
                    _ => None,
                };
                if let Some(top) = half {
                    svg += &format!("<rect x='{px}' y='{}' width='{w}' height='{}' fill='{}'/>\n", py + top, h / 2, hex(cell.fg, "#cccccc"));
                } else if !symbol.trim().is_empty() {
                    let bold = if cell.modifier.contains(Modifier::BOLD) { " font-weight='bold'" } else { "" };
                    svg += &format!("<text x='{px}' y='{}' fill='{}'{bold}>{symbol}</text>\n", py + 14, hex(cell.fg, "#cccccc"));
                }
            }
        }
        let community = name.contains("community");
        let logo = if community { crate::logo::community_pixels(theme, 108) } else { crate::logo::pixels(theme, 108) };
        let left = if community { 2.0 * w as f32 } else { 0.0 };
        // The logo is 3 lines tall, like in the terminal; drawn from a bigger one so it stays sharp.
        for (i, [r, g, b, solid]) in logo.into_iter().enumerate().filter(|(_, p)| p[3] > 0) {
            let (x, y) = (left + (i % 108) as f32 / 2.0, top as f32 + (i / 108) as f32 / 2.0);
            svg += &format!("<rect x='{x}' y='{y}' width='.5' height='.5' fill='rgb({r},{g},{b})' fill-opacity='{:.2}' shape-rendering='crispEdges'/>\n", solid as f32 / 255.0);
        }
        svg += "</svg>\n";
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("previews");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("{name}.svg")), svg).unwrap();
    }

    #[test]
    fn money_is_short() {
        for (usd, text) in [(0.0, "$0"), (1.5, "$1.5"), (12.34, "$12.34"), (10.0, "$10"), (100.0, "$100"), (0.0033, "$0.0033"), (0.00001, "$0"), (0.1, "$0.1"), (0.999, "$1")] {
            assert_eq!(money(usd), text);
        }
    }

    #[test]
    fn pasted_lines_stay_lines() {
        let rows = |text| input_rows(text, 4).into_iter().map(|(start, text)| format!("{start}:{text}")).collect::<Vec<_>>().join(" ");
        assert_eq!(rows(""), "0:");
        assert_eq!(rows("abcdef"), "0:abcd 4:ef");
        assert_eq!(rows("abcd"), "0:abcd 4:");
        assert_eq!(rows("a:\n  b\n\nc"), "0:a: 3:  b 7: 8:c");
        // Typed at the end of the last line, and drawn on its own rows.
        let mut app = crate::App::new();
        app.set_input("if x:\n    y()".into());
        let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(60, 30)).unwrap();
        terminal.draw(|frame| app.draw(frame)).unwrap();
        assert_eq!(app.cursor_spot, (9, 27)); // "      y()" on the second input row
    }

    #[test]
    fn codex_is_blue_everywhere() {
        let mut app = crate::App::new();
        app.theme = "default".into();
        app.asking = true;
        let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
        for (mode, asked, blue) in [(Mode::Rust, Ai::Claude, false), (Mode::Rust, Ai::Codex, true), (Mode::Codex, Ai::Codex, true), (Mode::Codex, Ai::Claude, false)] {
            (app.mode, app.asked) = (mode, asked);
            terminal.draw(|frame| app.draw(frame)).unwrap();
            let salmon = terminal.backend().buffer().content.iter().any(|cell| [ACCENT, SHIMMER].contains(&cell.fg));
            assert_eq!(salmon, !blue, "{} mode, asking {}", mode.name(), asked.name());
        }
    }

    #[test]
    fn clicking_the_mode_switches_it() {
        use ratatui::crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
        let mut app = crate::App::new();
        let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
        crate::codex::TEST_READY.set(true);
        for mode in [Mode::Python, Mode::JavaScript, Mode::Java, Mode::CSharp, Mode::Cpp, Mode::Claude, Mode::Codex, Mode::Rust] {
            terminal.draw(|frame| app.draw(frame)).unwrap();
            let area = app.clickable.iter().find(|(_, click)| *click == Click::Mode).unwrap().0;
            let click = MouseEvent { kind: MouseEventKind::Down(MouseButton::Left), column: area.x + 6, row: area.y, modifiers: KeyModifiers::NONE };
            app.mouse(click);
            app.mouse(MouseEvent { kind: MouseEventKind::Up(MouseButton::Left), ..click });
            assert_eq!(app.mode, mode);
        }
    }

    #[test]
    fn long_input_wraps_onto_more_rows() {
        let mut app = crate::App::new();
        app.input = "a".repeat(250); // a 40-wide screen holds 38 letters a row: 7 rows
        app.cursor = 250;
        let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(40, 30)).unwrap();
        terminal.draw(|frame| app.draw(frame)).unwrap();
        let input = app.clickable.iter().find(|(_, click)| *click == Click::Input).unwrap().0;
        assert_eq!(input.height, 7);
        assert_eq!(app.cursor_spot, (2 + 250 % 38, input.y + 6)); // the cursor sits after the last letter
        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(0, input.y)].symbol(), "›");
        assert_eq!(buffer[(2, input.y + 1)].symbol(), "a"); // the next row lines up under the first
    }

    #[test]
    #[ignore] // makes pictures, run with: cargo test -- --ignored previews
    fn previews() {
        std::fs::write("previews/community.rgba", crate::logo::community_pixels("default", 1024).concat()).unwrap();
        for size in [40, 128] {
            std::fs::write(format!("previews/logo-{size}.rgba"), crate::logo::pixels("default", size).concat()).unwrap(); // for the website
        }
        crate::community::example_pages(|name, draw| save_drawing(name, "default", 0, draw));
        let mut app = crate::App::new();
        save_preview(&mut app, "1-start");

        app.input = "ne".into();
        app.cursor = 2;
        save_preview(&mut app, "2-command-list");

        app.input.clear();
        app.cursor = 0;
        app.say("> run", Color::White);
        let mut problems = crate::runner::Problems::default();
        for (line, color) in [
            ("   Compiling hello v0.1.0 (C:\\Users\\you\\hello)", Color::DarkGray),
            ("warning: unused variable: `x`", Color::LightRed),
            (" --> src/main.rs:2:9", Color::DarkGray),
            ("  |", Color::DarkGray),
            ("2 |     let x = 5;", Color::DarkGray),
            ("  |         ^ help: if this is intentional, prefix it with an underscore: `_x`", Color::DarkGray),
            ("", Color::DarkGray),
            ("error[E0382]: borrow of moved value: `a`", Color::LightRed),
            (" --> src/main.rs:4:20", Color::DarkGray),
            ("  |", Color::DarkGray),
            ("3 |     let b = a;", Color::DarkGray),
            ("  |             - value moved here", Color::DarkGray),
            ("4 |     println!(\"{a}\");", Color::DarkGray),
            ("  |               ^^^ value borrowed here after move", Color::DarkGray),
            ("  = note: move occurs because `a` has type `String`, which does not implement the `Copy` trait", Color::DarkGray),
            ("error: could not compile `hello` (bin \"hello\") due to 1 previous error; 1 warning emitted", Color::LightRed),
        ] {
            problems.add(line, None);
            app.say(line, color);
        }
        app.say("* Ran for 0.8s", Color::DarkGray);
        problems.summary(101).iter().for_each(|line| app.say(line, ERROR));
        save_preview(&mut app, "3-failed-run");

        app.lines.clear();
        app.say("> help", Color::White);
        for line in crate::commands::HELP {
            app.say(line, if line.starts_with("  ") { BLUE } else { TEXT });
        }
        save_preview(&mut app, "4-help");

        // A misspelled command: PowerShell's long error is hidden, one friendly hint is shown.
        app.lines.clear();
        app.say("> cargos", Color::White);
        let mut problems = crate::runner::Problems::default();
        for line in [
            "cargos : The term 'cargos' is not recognized as the name of a cmdlet, function, script file, or operable program. Check",
            "the spelling of the name, or if a path was included, verify that the path is correct and try again.",
            "At line:1 char:1",
            "+ cargos",
            "+ ~~~~~~",
            "    + CategoryInfo          : ObjectNotFound: (cargos:String) [], CommandNotFoundException",
            "    + FullyQualifiedErrorId : CommandNotFoundException",
        ] {
            assert!(!problems.add(line, None)); // all hidden
        }
        app.say("* Ran for 0.3s", Color::DarkGray);
        app.say("x 'cargos' isn't a command.", ERROR);
        app.say("Did you mean cargo?", ERROR);
        app.say("> ask", Color::White);
        app.say("This command needs more. Usage: ask QUESTION   e.g. ask what does &mut mean?", ERROR);
        save_preview(&mut app, "6-error");

        // ask: first the model picker.
        app.say("> ask why did cargos fail?", Color::White);
        app.open_picker(crate::ask::Pick::Model, Some("why did cargos fail?".into()));
        save_preview(&mut app, "7-picker");
        app.open_picker(crate::ask::Pick::OtherModel, None);
        save_preview(&mut app, "7-picker-other");
        app.picker = None;
        app.mode = Mode::Claude;
        app.set_input("what is a crate?".into());
        save_preview(&mut app, "7-claude-mode");
        crate::codex::TEST_READY.set(true);
        app.mode = Mode::Python;
        app.language = Mode::Python;
        app.set_input("r".into());
        save_preview(&mut app, "14-python-mode");
        for (mode, name) in [(Mode::JavaScript, "javascript"), (Mode::Java, "java"), (Mode::CSharp, "csharp"), (Mode::Cpp, "cpp")] {
            (app.mode, app.language, app.show_all) = (mode, mode, true);
            app.set_input(String::new());
            app.show_all = true;
            save_preview(&mut app, &format!("14-{name}-mode"));
        }
        app.show_all = false;
        app.set_input(String::new());
        app.language = Mode::Rust;
        app.mode = Mode::Codex;
        save_preview(&mut app, "14-codex-mode");
        app.open_picker(crate::ask::Pick::Model, None);
        save_preview(&mut app, "14-codex-models");
        app.picker = None;
        app.mode = Mode::Rust;
        crate::codex::TEST_READY.set(false);
        app.set_input(String::new());

        // Then Claude works, with its answer streaming in.
        app.picker = None;
        app.asking = true;
        app.ai_started = std::time::Instant::now() - std::time::Duration::from_secs(12);
        for json in [
            r#"{"type":"stream_event","event":{"type":"message_start","message":{}}}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"You typed `cargos`, with an extra **s**.\n\nThe tool is called "}}}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"`cargo`. Try:\n\n```\ncargo run\n```\n"}}}"#,
        ] {
            app.stream(json);
        }
        app.tokens.reported(340);
        save_preview(&mut app, "5-ask-thinking");

        app.asking = false;
        app.say("* Worked for 14.5s · 42768 tokens · $0.0033 · 5h 4% · week 60%", Color::DarkGray);
        save_preview(&mut app, "5-ask");

        // Claude asks something back: the end of its answer becomes a card.
        for text in ["Your program runs! Your code is in `src/main.rs`.", "Read more at https://doc.rust-lang.org/book", "", "❓ What do you want to build next?",
            "1. Guessing game — practise loops and reading input", "2. Todo list — practise structs and vectors",
            "3. Temperature converter — practise functions and maths"] {
            app.say(text, ANSWER);
        }
        app.find_question();
        app.say("* Worked for 6.2s · 21040 tokens · $0.0019", Color::DarkGray);
        save_preview(&mut app, "8-question");

        // Codex asks more things: a page each, in its own blue.
        app.question = None;
        app.asked = Ai::Codex;
        for text in ["I can make that game.", "", "❓ How hard should it be?", "1. Easy — numbers to 10", "2. Hard — numbers to 1000", "❓ How many tries?", "1. Five", "2. No limit"] {
            app.say(text, ANSWER);
        }
        app.find_question();
        app.question_key(ratatui::crossterm::event::KeyCode::Char('1'));
        save_preview(&mut app, "8-question-pages");
        app.question = None;
        app.say("Codex was told: Remote Control is on.", ACCENT);
        app.asking = true;
        save_preview(&mut app, "5-codex-thinking");
        app.asking = false;
        app.asked = Ai::Claude;

        // Claude wants to make a file for your project: the Yes/No card.
        app.question = None;
        app.approval = Some(crate::approve::Approval {
            id: "1".into(),
            tool: "Write".into(),
            input: serde_json::json!({"file_path": "C:\\Users\\you\\rust-practice\\guessing-game\\src\\main.rs",
                "content": "use std::io;\n\nfn main() {\n    println!(\"Guess the number!\");\n    let mut guess = String::new();\n    io::stdin().read_line(&mut guess).expect(\"Failed to read line\");\n    println!(\"You guessed: {guess}\");\n}"}),
            ..Default::default()
        });
        app.asking = true;
        save_preview(&mut app, "9-approve");
        // A long command, with pages.
        app.approval = Some(crate::approve::Approval {
            tool: "PowerShell".into(),
            input: serde_json::json!({"description": "List project files, Rust version and GPU model",
                "command": "Get-ChildItem | Select-Object Mode,Name | Format-Table -HideTableHeaders; cargo --version; rustc -vV | Select-String host; ".repeat(12)}),
            page: 1,
            ..Default::default()
        });
        save_preview(&mut app, "9-approve-pages");

        // Your own theme: the colour list, and a project zipped to share.
        crate::mytheme::use_for_test([[255, 79, 163], [92, 225, 230], [255, 209, 234], [242, 242, 242], [138, 138, 168], [42, 33, 64], [155, 231, 255], [20, 15, 34], [255, 79, 163], [255, 255, 255]]);
        app.theme = "mine".into();
        app.approval = None;
        app.asking = false;
        app.lines.clear();
        app.say("> color", TEXT);
        for (line, color) in crate::commands::color_lines() {
            app.say(&line, color);
        }
        app.say("> color highlight #5ce1e6", TEXT);
        app.say("highlight is now #5ce1e6. Theme: mine", ACCENT);
        app.say("> share", TEXT);
        app.say("Zipped hello to C:\\Users\\you\\Desktop\\hello.zip (without target and .git). Send it to a friend: they unzip it, go into it and type run.", ACCENT);
        save_preview(&mut app, "11-mine");
        std::fs::write("previews/11-mine-logo.ico", crate::logo::ico("mine")).unwrap();
        app.theme = "default".into();
        app.asking = false;
        app.approval = None;

        // The congratulations page, for each plan.
        for plan in ["pro", "max", "ultra"] {
            let (title, lines) = crate::plan::congrats_lines(plan);
            save_drawing(&format!("10-congrats-{plan}"), "default", 0, |frame| crate::setup::draw_page(frame, 7, &title, &lines));
        }

        // The update window and its changelog, with releases like GitHub's.
        let releases: Vec<serde_json::Value> = [("99.0.0", &["Something new", "Something better"][..])].into_iter()
            .chain(crate::commands::CHANGELOG.iter().map(|(version, notes)| (*version, *notes)))
            .map(|(version, notes)| serde_json::json!({"tag_name": format!("v{version}"), "body": notes.iter().map(|n| format!("- {n}\n")).collect::<String>(),
                "assets": [{"name": "Velora-Setup.exe", "size": 1_404_000, "browser_download_url": "https://x"}]}))
            .collect();
        let release = crate::update::for_preview(&serde_json::Value::from(releases).to_string());
        // Selected text: dragged over with the mouse, and Ctrl+A in the input.
        let mut selected = crate::App::new();
        selected.lines = vec![("> cargo run".into(), Color::White), ("Hello, world!".into(), Color::Reset), ("x 'cargos' isn't a command.".into(), ERROR)];
        selected.set_input("for i in range(3):\n    print(i)".into());
        selected.input_selected = true;
        for theme in ["default", "light", "gold"] {
            selected.theme = theme.into();
            selected.drag = Some(crate::select::Drag { from: (0, 5), to: (60, 7), text: String::new() });
            save_drawing(&format!("15-selected-{theme}"), theme, 0, |frame| {
                selected.draw(frame);
                selected.mark_drag(frame.buffer_mut());
            });
        }
        save_drawing("12-update", "default", 0, |frame| crate::setup::draw_page(frame, 7, "Velora Terminal update", &crate::update::choices(&release, 1)));
        save_drawing("12-changelog", "default", 0, |frame| crate::setup::draw_page(frame, 7, "Velora Terminal changelog", &crate::update::changelog(&release)));

        // Fable on Claude Pro: grey, and it says why.
        app.lines.clear();
        app.say("> model", TEXT);
        app.open_picker(crate::ask::Pick::Model, None);
        app.picker.as_mut().unwrap().selected = 3;
        crate::plan::use_plan("pro");
        app.picker_key(ratatui::crossterm::event::KeyCode::Enter);
        save_preview(&mut app, "13-fable-locked");
        crate::plan::use_plan("max");

        // The logo in every theme, big, and the program's own icon.
        for (theme, _) in THEMES {
            std::fs::write(format!("previews/logo-{theme}.ico"), crate::logo::ico(theme)).unwrap();
        }
        std::fs::write("assets/velora.ico", crate::logo::ico("default")).unwrap();
    }
}