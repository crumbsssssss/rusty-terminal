//! The ">_" logo, drawn from three simple shapes in the theme's colours: as a small picture at
//! the top of the screen (a "sixel" image) and as the Windows icon of the shortcuts.

use std::fs;
use std::process::{Command, Stdio};

use ratatui::style::Color;

/// The logo's colours for a theme: (tile top-left, tile bottom-right, the ">_" mark).
fn colours(theme: &str) -> ([u8; 3], [u8; 3], [u8; 3]) {
    if theme == "mine" {
        // Your own tile and mark colours: the tile goes from a bit lighter to a bit darker, like the others.
        let (tile, mark) = crate::mytheme::logo();
        return (tile.map(|c| c + (255 - c) / 4), tile.map(|c| (c as u16 * 72 / 100) as u8), mark);
    }
    let accent = match crate::ui::themed(theme, crate::ui::ACCENT, false) {
        Color::Rgb(r, g, b) => [r, g, b],
        _ => [215, 119, 87],
    };
    let light = accent.map(|c| c + (255 - c) / 4);
    let dark = accent.map(|c| (c as u16 * 72 / 100) as u8);
    // A bright tile (gold, neon, white...) gets a dark mark; the others a white one.
    let brightness = 0.3 * accent[0] as f32 + 0.59 * accent[1] as f32 + 0.11 * accent[2] as f32;
    let mark = if brightness > 150.0 { [28, 28, 28] } else { [255, 255, 255] };
    (light, dark, mark)
}

/// The shapes, on a 512 x 512 grid: a rounded square tile, and the ">" and "_" as thick lines.
fn in_tile(x: f32, y: f32) -> bool {
    let (cx, cy) = (x.clamp(116.0, 396.0), y.clamp(116.0, 396.0));
    (x - cx).powi(2) + (y - cy).powi(2) <= 116.0 * 116.0
}

fn on_mark(x: f32, y: f32) -> bool {
    const LINES: [((f32, f32), (f32, f32)); 3] = [
        ((144.0, 168.0), (246.0, 256.0)), // ">" top half
        ((246.0, 256.0), (144.0, 344.0)), // ">" bottom half
        ((280.0, 344.0), (368.0, 344.0)), // "_"
    ];
    LINES.iter().any(|&((ax, ay), (bx, by))| {
        // How far the point is from this line segment.
        let (dx, dy) = (bx - ax, by - ay);
        let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
        (x - ax - t * dx).powi(2) + (y - ay - t * dy).powi(2) <= 33.0 * 33.0
    })
}

fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    [0, 1, 2].map(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8)
}

/// The logo as `size` x `size` pixels: red, green, blue and how solid (0 = see-through).
pub(crate) fn pixels(theme: &str, size: usize) -> Vec<[u8; 4]> {
    let (light, dark, mark) = colours(theme);
    const SAMPLES: usize = 4; // 4 x 4 looks per pixel, for smooth edges
    let mut out = Vec::with_capacity(size * size);
    for y in 0..size {
        for x in 0..size {
            let (mut inside, mut marked) = (0, 0);
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let px = (x as f32 + (sx as f32 + 0.5) / SAMPLES as f32) * 512.0 / size as f32;
                    let py = (y as f32 + (sy as f32 + 0.5) / SAMPLES as f32) * 512.0 / size as f32;
                    if in_tile(px, py) {
                        inside += 1;
                        marked += on_mark(px, py) as usize;
                    }
                }
            }
            let tile = mix(light, dark, (x + y) as f32 / (2 * size) as f32);
            let [r, g, b] = mix(tile, mark, marked as f32 / inside.max(1) as f32);
            out.push([r, g, b, (inside * 255 / (SAMPLES * SAMPLES)) as u8]);
        }
    }
    out
}

/// The logo as a sixel image: text the terminal (Windows Terminal 1.22+) shows as a picture.
pub(crate) fn sixel(theme: &str, size: usize) -> String {
    let pixels = pixels(theme, size);
    // A sixel picture has at most 256 colours, so round the colours until they fit.
    let (mut palette, mut index) = (Vec::new(), Vec::new());
    for shift in 2..8 {
        palette.clear();
        index = pixels
            .iter()
            .map(|p| {
                (p[3] >= 128).then(|| {
                    let colour = [p[0] >> shift << shift, p[1] >> shift << shift, p[2] >> shift << shift];
                    palette.iter().position(|&c| c == colour).unwrap_or_else(|| {
                        palette.push(colour);
                        palette.len() - 1
                    })
                })
            })
            .collect();
        if palette.len() <= 256 {
            break;
        }
    }
    let mut out = format!("\x1bP0;1;0q\"1;1;{size};{size}"); // the 1 keeps unpainted pixels see-through
    for (i, c) in palette.iter().enumerate() {
        out += &format!("#{i};2;{};{};{}", c[0] as u32 * 100 / 255, c[1] as u32 * 100 / 255, c[2] as u32 * 100 / 255);
    }
    // Each line of sixel text paints a band 6 pixels tall, one colour at a time.
    for band in (0..size).step_by(6) {
        for colour in 0..palette.len() {
            let columns: Vec<u8> = (0..size)
                .map(|x| {
                    let bits = (0..6).filter(|k| band + k < size && index[(band + k) * size + x] == Some(colour));
                    63 + bits.fold(0, |acc, k| acc | 1 << k)
                })
                .collect();
            if columns.iter().all(|&c| c == 63) {
                continue;
            }
            out += &format!("#{colour}");
            for run in columns.chunk_by(|a, b| a == b) {
                let c = run[0] as char;
                if run.len() > 3 { out += &format!("!{}{c}", run.len()) } else { (0..run.len()).for_each(|_| out.push(c)) }
            }
            out.push('$'); // back to the start of the band for the next colour
        }
        out.push('-'); // the next band
    }
    out + "\x1b\\"
}

/// Where a theme's icon is saved.
pub(crate) fn icon_path(theme: &str) -> std::path::PathBuf {
    // Your own theme's icon gets a new name for new colours: Windows remembers an icon by its file name.
    let name = if theme == "mine" { format!("mine-{}", crate::mytheme::tag()) } else { theme.to_string() };
    crate::commands::data_dir().join("icons").join(format!("{name}.ico"))
}

/// The logo as a Windows .ico file with sizes from 16 to 256 pixels.
pub(crate) fn ico(theme: &str) -> Vec<u8> {
    const SIZES: [usize; 5] = [16, 24, 32, 48, 256];
    let images: Vec<Vec<u8>> = SIZES.iter().map(|&n| bitmap(&pixels(theme, n), n)).collect();
    let mut out = vec![0, 0, 1, 0, SIZES.len() as u8, 0];
    let mut offset = 6 + 16 * SIZES.len();
    for (&n, image) in SIZES.iter().zip(&images) {
        out.extend([(n % 256) as u8, (n % 256) as u8, 0, 0]); // 256 is written as 0
        out.extend(1u16.to_le_bytes());
        out.extend(32u16.to_le_bytes());
        out.extend((image.len() as u32).to_le_bytes());
        out.extend((offset as u32).to_le_bytes());
        offset += image.len();
    }
    images.into_iter().for_each(|image| out.extend(image));
    out
}

/// One icon size as a bitmap: a header, the pixels bottom row first, then an empty mask.
fn bitmap(pixels: &[[u8; 4]], n: usize) -> Vec<u8> {
    let mask_row = n.div_ceil(32) * 4;
    let mut out = Vec::new();
    out.extend(40u32.to_le_bytes()); // header size
    out.extend((n as i32).to_le_bytes());
    out.extend((2 * n as i32).to_le_bytes()); // icons count the mask in the height
    out.extend(1u16.to_le_bytes());
    out.extend(32u16.to_le_bytes());
    out.extend(0u32.to_le_bytes());
    out.extend(((n * n * 4 + mask_row * n) as u32).to_le_bytes());
    out.extend([0u8; 16]);
    for y in (0..n).rev() {
        for p in &pixels[y * n..(y + 1) * n] {
            out.extend([p[2], p[1], p[0], p[3]]); // blue, green, red, alpha
        }
    }
    out.extend(vec![0u8; mask_row * n]); // the alpha above already says what is see-through
    out
}

/// Gives Rusty's icon the theme's colours: writes the icon file, the Windows Terminal profile
/// (its tab is called "Rusty"), and the desktop and Start menu shortcuts.
/// Returns the icon file. With `wait`, it waits until the shortcuts are made (for the setup page).
pub(crate) fn update_icons(theme: &str, wait: bool) -> std::path::PathBuf {
    let dir = crate::commands::data_dir();
    let icon = icon_path(theme);
    let data = ico(theme);
    if fs::create_dir_all(dir.join("icons")).is_err() || fs::write(&icon, &data).is_err() {
        return icon;
    }
    crate::setup::set_display_icon(&icon.display().to_string());
    let home = crate::commands::home();
    let profile = serde_json::json!({ "profiles": [{
        "guid": "{6f1d3c2a-8b47-4e1f-9a2d-52757374792d}",
        "name": "Rusty Terminal",
        "commandline": crate::setup::exe(),
        "startingDirectory": home.join("rust-practice"),
        "icon": icon,
        "tabTitle": "Rusty",
        "suppressApplicationTitle": true,
    }]});
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let fragments = std::path::Path::new(&local).join("Microsoft").join("Windows Terminal").join("Fragments").join("RustyTerminal");
        if fs::create_dir_all(&fragments).is_ok() {
            let _ = fs::write(fragments.join("rusty.json"), profile.to_string());
        }
    }
    // PowerShell makes the shortcuts. A new icon path is what makes Windows show the new colour.
    let script = format!(
        "$s = New-Object -ComObject WScript.Shell
foreach ($p in @(([Environment]::GetFolderPath('Desktop') + '\\Rusty Terminal.lnk'), ($env:APPDATA + '\\Microsoft\\Windows\\Start Menu\\Programs\\Rusty Terminal.lnk'))) {{
  $l = $s.CreateShortcut($p)
  $l.TargetPath = $env:LOCALAPPDATA + '\\Microsoft\\WindowsApps\\wt.exe'
  $l.Arguments = '-p \"Rusty Terminal\" \"{exe}\"'
  $l.WorkingDirectory = $env:USERPROFILE + '\\rust-practice'
  $l.IconLocation = '{}' + ',0'
  $l.Save()
}}",
        icon.display(),
        exe = crate::setup::exe().display()
    );
    // -EncodedCommand takes the script as UTF-16 in base64, so no quotes get lost on the way.
    let utf16: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut powershell = Command::new("powershell");
    powershell
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-EncodedCommand", &crate::base64(&utf16)])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if wait {
        let _ = powershell.status();
    } else {
        let _ = powershell.spawn();
    }
    icon
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_the_logo() {
        let px = pixels("rust", 64);
        assert_eq!(px[0][3], 0); // the rounded corner is see-through
        assert_eq!(px[32 * 64 + 31][3], 255); // the middle is solid
        let mark = px[(256 * 64 / 512) * 64 + 246 * 64 / 512]; // the tip of the ">"
        assert_eq!(&mark[..3], &[255, 255, 255]);
    }

    #[test]
    fn makes_a_sixel_and_an_icon() {
        let six = sixel("claude", 54);
        assert!(six.starts_with("\x1bP0;1;0q") && six.ends_with("\x1b\\"));
        let ico = ico("dark");
        assert_eq!(&ico[..6], &[0, 0, 1, 0, 5, 0]);
        assert_eq!(colours("dark").2, [28, 28, 28]); // a white tile gets a dark mark
    }
}
