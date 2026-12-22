//! Your own theme ("theme mine"): pick a hex code for every colour, the logo too.
//! "color accent #ff8800" sets one, "color" lists them, "color reset" goes back to the start.
//! They are saved in my-theme.txt, one per line, like "accent #ff8800".

use std::sync::Mutex;

use crate::commands::data_dir;

/// Each colour you can pick: its name, what it colours, and where it starts (Claude's colours).
pub(crate) const SLOTS: [(&str, &str, [u8; 3]); 10] = [
    ("accent", "bars, notices and the mode line", [215, 119, 87]),
    ("highlight", "command names and choices", [177, 185, 249]),
    ("shimmer", "the light sweeping over Claude's verb", [245, 178, 150]),
    ("text", "normal text", [220, 220, 220]),
    ("dim", "hints, paths and descriptions", [136, 136, 136]),
    ("command", "the band behind commands you ran", [55, 55, 55]),
    ("code", "code in Claude's answers", [140, 150, 205]),
    ("background", "the window's background", [12, 12, 12]),
    ("logo", "the logo's tile", crate::logo::BROWN),
    ("mark", "the >_ on the logo", crate::logo::CREAM),
];

/// Your colours, kept here so drawing doesn't read the file for every letter.
static COLOURS: Mutex<Option<[[u8; 3]; 10]>> = Mutex::new(None);

fn path() -> std::path::PathBuf {
    data_dir().join("my-theme.txt")
}

/// "#ff8800", "ff8800" or "#f80" -> [255, 136, 0].
pub(crate) fn parse_hex(text: &str) -> Option<[u8; 3]> {
    let hex = text.trim().trim_start_matches('#');
    let hex: String = match hex.len() {
        3 => hex.chars().flat_map(|c| [c, c]).collect(), // "f80" means "ff8800"
        6 => hex.to_string(),
        _ => return None,
    };
    let byte = |i: usize| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

pub(crate) fn hex(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// Your colours: from my-theme.txt the first time, then from memory.
pub(crate) fn colours() -> [[u8; 3]; 10] {
    let mut saved = COLOURS.lock().unwrap_or_else(|e| e.into_inner());
    *saved.get_or_insert_with(|| read(&std::fs::read_to_string(path()).unwrap_or_default()))
}

fn save(colours: [[u8; 3]; 10]) -> std::io::Result<()> {
    *COLOURS.lock().unwrap_or_else(|e| e.into_inner()) = Some(colours);
    std::fs::create_dir_all(data_dir())?;
    std::fs::write(path(), text(colours))
}

/// "color accent #ff8800": sets one colour. Says what went wrong if the name or hex code is off.
pub(crate) fn set(name: &str, value: &str) -> Result<(), String> {
    let i = SLOTS.iter().position(|(slot, _, _)| *slot == name).ok_or(format!("There's no colour called {name}. Type color to see them."))?;
    let c = parse_hex(value).ok_or(format!("{value} isn't a hex code. Use one like #ff8800."))?;
    let mut colours = colours();
    colours[i] = c;
    save(colours).map_err(|e| e.to_string())
}

pub(crate) fn reset() -> std::io::Result<()> {
    save(SLOTS.map(|(_, _, start)| start))
}

/// A short tag of the logo's tile and mark, for the icon's file name
/// (a new name each time, because Windows remembers an icon by its file).
pub(crate) fn tag(colours: [[u8; 3]; 10]) -> String {
    format!("{}{}", hex(colours[8]), hex(colours[9])).replace('#', "")
}

/// The extension theme that was used last, so drawing doesn't read its file for every letter.
static EXTENSION: Mutex<Option<(String, [[u8; 3]; 10])>> = Mutex::new(None);

/// Where extensions from the community are: one file of colours each.
pub(crate) fn extension_path(name: &str) -> std::path::PathBuf {
    data_dir().join("themes").join(format!("{name}.txt"))
}

/// The colours of "mine" or of an extension. None for Velora's own themes.
pub(crate) fn of(theme: &str) -> Option<[[u8; 3]; 10]> {
    if theme == "mine" {
        return Some(colours());
    }
    let mut last = EXTENSION.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((name, colours)) = &*last
        && name == theme
    {
        return Some(*colours);
    }
    if crate::ui::THEMES.iter().any(|(name, _)| *name == theme) {
        return None;
    }
    let colours = read(&std::fs::read_to_string(extension_path(theme)).ok()?);
    *last = Some((theme.to_string(), colours));
    Some(colours)
}

/// An extension was added or removed: read it from its file again.
pub(crate) fn forget_extension() {
    *EXTENSION.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Your colours as the text of a theme file.
pub(crate) fn text(colours: [[u8; 3]; 10]) -> String {
    SLOTS.iter().zip(colours).map(|((name, _, _), c)| format!("{name} {}\n", hex(c))).collect()
}

/// Reads a theme file; a colour that isn't in it stays Velora's own.
fn read(text: &str) -> [[u8; 3]; 10] {
    let mut colours = SLOTS.map(|(_, _, start)| start);
    for line in text.lines() {
        if let Some((name, value)) = line.split_once(' ')
            && let Some(i) = SLOTS.iter().position(|(slot, _, _)| *slot == name)
            && let Some(c) = parse_hex(value)
        {
            colours[i] = c;
        }
    }
    colours
}

/// Previews use these colours without touching your saved ones.
#[cfg(test)]
pub(crate) fn use_for_test(colours: [[u8; 3]; 10]) {
    *COLOURS.lock().unwrap_or_else(|e| e.into_inner()) = Some(colours);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_hex_codes() {
        assert_eq!(parse_hex("#ff8800"), Some([255, 136, 0]));
        assert_eq!(parse_hex("FF8800"), Some([255, 136, 0]));
        assert_eq!(parse_hex("#f80"), Some([255, 136, 0]));
        assert_eq!(parse_hex("#ff88"), None);
        assert_eq!(parse_hex("#gg0000"), None);
        assert_eq!(hex([255, 136, 0]), "#ff8800");
    }
}
