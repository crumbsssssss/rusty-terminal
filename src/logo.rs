//! Velora's logo, a ">_" full of code on a rounded tile in the theme's colours (or your own picture, with
//! "logo FILE"): as a small picture at the top of the screen (a "sixel" image) and as the
//! Windows icon of the shortcuts.

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Mutex;

use ratatui::style::Color;

/// Velora's own colours: a brown tile with a cream ">_".
pub(crate) const BROWN: [u8; 3] = [59, 36, 22];
pub(crate) const CREAM: [u8; 3] = [245, 230, 200];

/// The logo's colours for a theme: (tile top-left, tile bottom-right, the ">_").
fn colours(theme: &str) -> ([u8; 3], [u8; 3], [u8; 3]) {
    if theme == "default" {
        return (BROWN, BROWN, CREAM); // the default theme has the default logo
    }
    if theme == "dev" {
        return ([78, 80, 88], [78, 80, 88], [255, 255, 255]); // grey with a white ">_"
    }
    if let Some(own) = crate::mytheme::of(theme) {
        return (own[8], own[8], own[9]); // exactly the colours you (or an extension) picked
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

/// The code logo's colours for a theme: (tile, between the letters, the letters, the thin line around the ">_").
fn code_colours(theme: &str) -> [[u8; 3]; 4] {
    if theme == "default" {
        return [[20, 11, 7], [74, 40, 20], [255, 179, 143], [238, 133, 90]];
    }
    let (light, dark, mark) = colours(theme);
    if theme == "dev" || crate::mytheme::of(theme).is_some() {
        return [dark, mix(dark, mark, 0.2), mark, mark]; // exactly your two colours
    }
    [mix([0; 3], dark, 0.12), mix([0; 3], dark, 0.45), mix(light, [255; 3], 0.4), light]
}

/// The shapes, on a 512 x 512 grid: a rounded square tile, and the ">_": Velora's V
/// on its side (by its corners), then a bar.
fn in_tile(x: f32, y: f32) -> bool {
    let (cx, cy) = (x.clamp(116.0, 396.0), y.clamp(116.0, 396.0));
    (x - cx).powi(2) + (y - cy).powi(2) <= 116.0 * 116.0
}

const V: [(f32, f32); 7] = [(108.7, 374.9), (108.7, 300.0), (201.2, 256.0), (108.7, 212.0), (108.7, 137.1), (302.5, 231.1), (302.5, 280.9)];
const BAR: [(f32, f32); 4] = [(263.8, 325.0), (403.3, 325.0), (403.3, 374.9), (263.8, 374.9)];

/// Is this spot at most `wide` from the outline of the ">_"?
fn on_edge(x: f32, y: f32, wide: f32) -> bool {
    [&V[..], &BAR[..]].iter().any(|shape| {
        (0..shape.len()).any(|i| {
            let ((ax, ay), (bx, by)) = (shape[i], shape[(i + 1) % shape.len()]);
            let along = (((x - ax) * (bx - ax) + (y - ay) * (by - ay)) / ((bx - ax).powi(2) + (by - ay).powi(2))).clamp(0.0, 1.0);
            (x - ax - along * (bx - ax)).hypot(y - ay - along * (by - ay)) <= wide
        })
    })
}

fn on_mark(x: f32, y: f32, size: usize) -> bool {
    // In the smallest icon the "_" is two whole pixels thick, or it would nearly disappear.
    let bar = if size <= 16 { 320.0..384.0 } else { 325.0..374.9 };
    if (263.8..403.3).contains(&x) && bar.contains(&y) {
        return true;
    }
    // Walk right from the point: it is inside the shape if that crosses its edges an odd number of times.
    (0..V.len()).fold(false, |inside, i| {
        let ((ax, ay), (bx, by)) = (V[i], V[(i + 1) % V.len()]);
        let crosses = (ay > y) != (by > y) && x < ax + (y - ay) * (bx - ax) / (by - ay);
        inside != crosses
    })
}

/// Velora community's mark, on the same tile: three people, the middle one in front.
fn on_people(x: f32, y: f32) -> bool {
    let x = (x - 256.0).abs(); // the left half is the right half mirrored
    // A head and shoulders in the middle of `cx`; `more` makes it that much bigger all around.
    let person = |cx: f32, head: f32, radius: f32, bottom: f32, wide: f32, tall: f32, more: f32| {
        let dx = x - cx;
        dx.powi(2) + (y - head).powi(2) <= (radius + more).powi(2) || (y <= bottom + more && (dx / (wide + more)).powi(2) + ((y - bottom) / (tall + more)).powi(2) <= 1.0)
    };
    let front = |more| person(0.0, 182.0, 58.0, 384.0, 104.0, 124.0, more);
    front(0.0) || (person(126.0, 214.0, 41.0, 356.0, 74.0, 90.0, 0.0) && !front(20.0))
}

/// Your own logo picture is kept as 256 x 256 pixels, 4 bytes each: blue, green, red, how solid.
const PICTURE: usize = 256;

/// Your own picture, kept here so the file is read once. The outer None: not read yet.
static OWN: Mutex<Option<Option<Vec<u8>>>> = Mutex::new(None);

fn own_path() -> std::path::PathBuf {
    crate::commands::data_dir().join("logo.bin")
}

fn own() -> Option<Vec<u8>> {
    let mut own = OWN.lock().unwrap_or_else(|e| e.into_inner());
    own.get_or_insert_with(|| if cfg!(test) { None } else { fs::read(own_path()).ok().filter(|p| p.len() == PICTURE * PICTURE * 4) }).clone()
}

/// "logo FILE": uses a picture (png, jpg, bmp, gif or ico) as the logo. PowerShell opens and shrinks it
/// (ImageMagick on Linux and macOS).
pub(crate) fn use_picture(file: &Path) -> Result<(), String> {
    const SCRIPT: &str = "$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$from = [Drawing.Image]::FromFile($env:VELORA_FROM); $n = 256
$to = New-Object Drawing.Bitmap $n, $n, ([Drawing.Imaging.PixelFormat]::Format32bppArgb)
$g = [Drawing.Graphics]::FromImage($to); $g.InterpolationMode = 'HighQualityBicubic'
$k = [Math]::Min($n / $from.Width, $n / $from.Height); $w = $from.Width * $k; $h = $from.Height * $k
$g.DrawImage($from, [single](($n - $w) / 2), [single](($n - $h) / 2), [single]$w, [single]$h)
$d = $to.LockBits((New-Object Drawing.Rectangle 0, 0, $n, $n), 'ReadOnly', 'Format32bppArgb')
$bytes = New-Object byte[] ($n * $n * 4)
[Runtime.InteropServices.Marshal]::Copy($d.Scan0, $bytes, 0, $bytes.Length)
[IO.File]::WriteAllBytes($env:VELORA_TO, $bytes)";
    let made = own_path().with_extension("new"); // the old logo stays if this goes wrong
    fs::create_dir_all(crate::commands::data_dir()).map_err(|e| e.to_string())?;
    let mut shrink = crate::os::shell(SCRIPT);
    shrink.env("VELORA_FROM", file).env("VELORA_TO", &made);
    if !crate::os::WINDOWS {
        let program = crate::os::find("magick").or_else(|| crate::os::find("convert"));
        let install = if crate::os::MAC { "brew install imagemagick" } else { "e.g. sudo apt install imagemagick" };
        shrink = Command::new(program.ok_or(format!("Velora needs ImageMagick to read pictures. Install it first: {install}"))?);
        // [0]: only the first picture of a gif.
        shrink.arg(format!("{}[0]", file.display())).args(["-background", "none", "-resize", "256x256", "-gravity", "center", "-extent", "256x256", "-depth", "8"]);
        shrink.arg(format!("bgra:{}", made.display()));
    }
    let out = shrink.stdin(Stdio::null()).output().map_err(|e| e.to_string())?;
    if !out.status.success() || fs::metadata(&made).map_or(0, |f| f.len()) != (PICTURE * PICTURE * 4) as u64 {
        let _ = fs::remove_file(&made);
        return Err("It can't be opened as a picture. Use a png, jpg, bmp, gif or ico file.".into());
    }
    fs::rename(&made, own_path()).map_err(|e| e.to_string())?;
    *OWN.lock().unwrap_or_else(|e| e.into_inner()) = None; // read the new one next time
    Ok(())
}

/// "logo reset": back to Velora's ">_".
pub(crate) fn use_default() {
    let _ = fs::remove_file(own_path());
    *OWN.lock().unwrap_or_else(|e| e.into_inner()) = Some(None);
}

/// Your picture at another size: each new pixel is the average of the old ones it covers.
fn resize(picture: &[u8], size: usize) -> Vec<[u8; 4]> {
    let covers = |i: usize| {
        let start = i * PICTURE / size;
        start..((i + 1) * PICTURE).div_ceil(size).clamp(start + 1, PICTURE)
    };
    let mut out = Vec::with_capacity(size * size);
    for y in 0..size {
        for x in 0..size {
            let (mut sum, mut solid, mut count) = ([0u32; 3], 0, 0);
            for py in covers(y) {
                for px in covers(x) {
                    let p = &picture[(py * PICTURE + px) * 4..][..4];
                    let alpha = p[3] as u32;
                    (0..3).for_each(|i| sum[i] += p[2 - i] as u32 * alpha); // see-through pixels don't add colour
                    solid += alpha;
                    count += 1;
                }
            }
            let [r, g, b] = sum.map(|c| (c / solid.max(1)) as u8);
            out.push([r, g, b, (solid / count) as u8]);
        }
    }
    out
}

fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    [0, 1, 2].map(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8)
}

/// The logo as `size` x `size` pixels: red, green, blue and how solid (0 = see-through).
pub(crate) fn pixels(theme: &str, size: usize) -> Vec<[u8; 4]> {
    if let Some(picture) = own() {
        return resize(&picture, size);
    }
    code_logo(theme, size)
}

/// The ">_" cut out of code. Too small for letters? Then it's plain.
fn code_logo(theme: &str, size: usize) -> Vec<[u8; 4]> {
    let [tile, between, letters, line] = code_colours(theme);
    // Pictures of code, one byte per pixel: small letters for a big logo, big ones for a small logo.
    let (code, wide): (&[u8], usize) = if size > 128 { (include_bytes!("../assets/code-big.bin"), 256) } else { (include_bytes!("../assets/code-small.bin"), 128) };
    const SAMPLES: usize = 4;
    const ZOOM: f32 = 1.28; // the mark fills more of the tile, so there's room for letters
    let mut out = Vec::with_capacity(size * size);
    for i in 0..size * size {
        let (mut inside, mut sum) = (0, [0u32; 3]);
        for k in 0..SAMPLES * SAMPLES {
            let at = |pixel: usize, k: usize| (pixel as f32 + (k as f32 + 0.5) / SAMPLES as f32) * 512.0 / size as f32;
            let (x, y) = (at(i % size, k % SAMPLES), at(i / size, k / SAMPLES));
            if !in_tile(x, y) {
                continue;
            }
            let (mx, my) = ((x - 256.0) / ZOOM + 256.0, (y - 256.0) / ZOOM + 256.0);
            let colour = if !on_mark(mx, my, size) {
                tile
            } else if size <= 24 || on_edge(mx, my, 512.0 / ZOOM / size.min(170) as f32) {
                line
            } else {
                let spot = |v: f32| v as usize * wide / 512;
                mix(between, letters, code[spot(y) * wide + spot(x)] as f32 / 255.0)
            };
            inside += 1;
            (0..3).for_each(|c| sum[c] += colour[c] as u32);
        }
        let [r, g, b] = sum.map(|c| (c / inside.max(1)) as u8);
        out.push([r, g, b, (inside * 255 / (SAMPLES * SAMPLES) as u32) as u8]);
    }
    out
}

/// Velora community's logo, the same way.
pub(crate) fn community_pixels(theme: &str, size: usize) -> Vec<[u8; 4]> {
    draw(theme, size, on_people)
}

/// The theme's tile with a mark on it.
fn draw(theme: &str, size: usize, on_mark: impl Fn(f32, f32) -> bool) -> Vec<[u8; 4]> {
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

/// The logo for this terminal: a real picture where it can show one, else made of blocks, `columns` wide.
pub(crate) fn picture(pixels: &[[u8; 4]], size: usize, columns: u16) -> String {
    if crate::os::shows_pictures() { sixel(pixels, size, 0) } else { blocks(pixels, size, columns as usize) }
}

/// A picture of letters: 3 rows of ▀▌▚ and friends. Each letter is 2 x 2 dots in two colours.
fn blocks(pixels: &[[u8; 4]], size: usize, columns: usize) -> String {
    const ROWS: usize = 3;
    const SHAPES: [&str; 16] = [" ", "▘", "▝", "▀", "▖", "▌", "▞", "▛", "▗", "▚", "▐", "▜", "▄", "▙", "▟", "█"];
    // The average colour of one dot; None where the picture is see-through.
    let dot = |x: usize, y: usize| {
        let part = |i: usize, parts: usize| i * size / parts..((i + 1) * size / parts).max(i * size / parts + 1).min(size);
        let (mut sum, mut solid, mut count) = ([0u32; 3], 0u32, 0u32);
        for py in part(y, 2 * ROWS) {
            for px in part(x, 2 * columns) {
                let [r, g, b, alpha] = pixels[py * size + px].map(u32::from);
                [r, g, b].iter().zip(&mut sum).for_each(|(c, sum)| *sum += c * alpha);
                solid += alpha;
                count += 255;
            }
        }
        (solid * 2 > count).then(|| sum.map(|c| (c / solid) as u8))
    };
    let bright = |c: [u8; 3]| c.iter().map(|&c| u32::from(c)).sum::<u32>();
    let mean = |dots: &[[u8; 3]]| [0, 1, 2].map(|i| (dots.iter().map(|c| u32::from(c[i])).sum::<u32>() / dots.len().max(1) as u32) as u8);
    let colour = |layer: u8, c: [u8; 3]| {
        if crate::os::few_colours() { format!("\x1b[{layer};5;{}m", crate::os::nearest_colour(c)) } else { format!("\x1b[{layer};2;{};{};{}m", c[0], c[1], c[2]) }
    };
    let mut out = String::new();
    for row in 0..ROWS {
        for column in 0..columns {
            let dots = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(x, y)| dot(2 * column + x, 2 * row + y));
            let seen: Vec<[u8; 3]> = dots.into_iter().flatten().collect();
            let (low, high) = (seen.iter().map(|c| bright(*c)).min().unwrap_or(0), seen.iter().map(|c| bright(*c)).max().unwrap_or(0));
            // A see-through dot, or one colour: that colour in front. Else the bright dots in front of the dark ones.
            let two = seen.len() == 4 && high - low > 90;
            let front = dots.map(|c| c.is_some_and(|c| !two || bright(c) * 2 > low + high));
            let pick = |wanted: bool| mean(&dots.iter().zip(front).filter(|(_, front)| *front == wanted).filter_map(|(c, _)| *c).collect::<Vec<_>>());
            let shape = front.iter().enumerate().map(|(i, on)| usize::from(*on) << i).sum::<usize>();
            out += "\x1b[0m";
            if shape > 0 {
                out += &colour(38, pick(true));
            }
            if two {
                out += &colour(48, pick(false));
            }
            out += SHAPES[shape];
        }
        out += &format!("\x1b[0m\x1b[{columns}D\x1b[1B"); // back to the left, one row down
    }
    out
}

/// The logo as a sixel image: text the terminal (Windows Terminal 1.22+) shows as a picture.
/// `top` empty pixels above it put it in the middle of the lines next to it.
pub(crate) fn sixel(pixels: &[[u8; 4]], size: usize, top: usize) -> String {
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
    index.splice(0..0, vec![None; top * size]);
    let height = top + size;
    let mut out = format!("\x1bP0;1;0q\"1;1;{size};{height}"); // the 1 keeps unpainted pixels see-through
    for (i, c) in palette.iter().enumerate() {
        out += &format!("#{i};2;{};{};{}", c[0] as u32 * 100 / 255, c[1] as u32 * 100 / 255, c[2] as u32 * 100 / 255);
    }
    // Each line of sixel text paints a band 6 pixels tall, one colour at a time.
    for band in (0..height).step_by(6) {
        for colour in 0..palette.len() {
            let columns: Vec<u8> = (0..size)
                .map(|x| {
                    let bits = (0..6).filter(|k| band + k < height && index[(band + k) * size + x] == Some(colour));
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
    // Your own colours or picture get a new name each time: Windows remembers an icon by its file name.
    let name = match own() {
        Some(picture) => {
            let mut hasher = std::hash::DefaultHasher::new();
            std::hash::Hash::hash(&picture, &mut hasher);
            format!("own-{:x}", std::hash::Hasher::finish(&hasher))
        }
        None if let Some(own) = crate::mytheme::of(theme) => format!("{theme}-{}-code", crate::mytheme::tag(own)),
        None if theme == "default" => "default-code".into(),
        None if theme == "dev" => "grey-code".into(),
        None => format!("{theme}-code"), // a new name for each new logo, so Windows shows it
    };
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

/// Windows Terminal only looks at the profile (and so the tab's icon) again when its own settings file
/// is saved. This gives that file a new date, so the tab changes right away. What's in it stays the same.
#[cfg(windows)]
fn reload_terminal(local: &Path) {
    let settings = local.join("Packages/Microsoft.WindowsTerminal_8wekyb3d8bbwe/LocalState/settings.json");
    if let Ok(file) = fs::File::options().write(true).open(settings) {
        let _ = file.set_modified(std::time::SystemTime::now());
    }
}

/// Gives Velora's icon the theme's colours: writes the icon file, the Windows Terminal profile
/// (its tab is called "Velora"), and the desktop and Start menu shortcuts.
/// Returns the icon file. With `wait`, it waits until the shortcuts are made (for the setup page).
pub(crate) fn update_icons(theme: &str, wait: bool) -> std::path::PathBuf {
    let dir = crate::commands::data_dir();
    let icon = icon_path(theme);
    let data = ico(theme);
    if fs::create_dir_all(dir.join("icons")).is_err() || fs::write(&icon, &data).is_err() {
        return icon;
    }
    #[cfg(windows)]
    windows_icons(&icon, wait);
    #[cfg(not(windows))]
    launcher(theme, wait);
    icon
}

/// Linux: Velora in the apps menu, with its logo. macOS: a file on the Desktop that opens Velora in Terminal
/// (made by the setup page only, so it stays gone when you delete it).
#[cfg(not(windows))]
fn launcher(theme: &str, setup: bool) {
    let exe = crate::setup::exe().display().to_string();
    if crate::os::MAC {
        let file = crate::setup::launcher();
        if setup && fs::write(&file, format!("#!/bin/sh\nexec {}\n", crate::os::quoted(&exe))).is_ok() {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(file, fs::Permissions::from_mode(0o755));
        }
        return;
    }
    let icon = crate::commands::data_dir().join("icons").join("velora.svg");
    let _ = fs::write(&icon, svg(&pixels(theme, 128), 128));
    let file = crate::setup::launcher();
    let _ = file.parent().map(fs::create_dir_all);
    // Inside "", these four need a \ in front, and a % is written twice.
    let exec: String = exe.chars().flat_map(|c| [Some('\\').filter(|_| "\"`$\\".contains(c)), Some('%').filter(|_| c == '%'), Some(c)]).flatten().collect();
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName=Velora Terminal\nComment=A terminal made for learning Rust\nExec=\"{exec}\"\nIcon={}\nTerminal=true\nCategories=Development;\n",
        icon.display()
    );
    let _ = fs::write(file, entry);
}

/// The logo as an .svg file, which Linux menus show: a small rectangle for each run of pixels of one colour.
#[cfg(not(windows))]
fn svg(pixels: &[[u8; 4]], size: usize) -> String {
    let mut out = format!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 {size} {size}' shape-rendering='crispEdges'>");
    for (y, row) in pixels.chunks(size).enumerate() {
        let mut x = 0;
        for run in row.chunk_by(|a, b| a == b) {
            let [r, g, b, alpha] = run[0];
            if alpha > 0 {
                out += &format!("<rect x='{x}' y='{y}' width='{}' height='1' fill='#{r:02x}{g:02x}{b:02x}' fill-opacity='{:.2}'/>", run.len(), alpha as f32 / 255.0);
            }
            x += run.len();
        }
    }
    out + "</svg>"
}

/// The Windows part of update_icons: the Terminal profile, the shortcuts and the Installed apps icon.
#[cfg(windows)]
fn windows_icons(icon: &Path, wait: bool) {
    crate::setup::set_display_icon(&icon.display().to_string());
    let home = crate::commands::home();
    let profile = serde_json::json!({ "profiles": [{
        "guid": "{6f1d3c2a-8b47-4e1f-9a2d-56656c6f7261}",
        "name": "Velora Terminal",
        "commandline": crate::setup::exe(),
        "startingDirectory": home.join("rust-practice"),
        "icon": icon,
        "tabTitle": "Velora Terminal",
        "suppressApplicationTitle": true,
    }]});
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let fragments = std::path::Path::new(&local).join("Microsoft").join("Windows Terminal").join("Fragments").join("Velora");
        if fs::create_dir_all(&fragments).is_ok() {
            let file = fragments.join("velora.json");
            let changed = fs::read_to_string(&file).ok() != Some(profile.to_string());
            if changed && fs::write(file, profile.to_string()).is_ok() {
                reload_terminal(Path::new(&local));
            }
        }
    }
    // PowerShell makes the shortcuts. A new icon path is what makes Windows show the new colour.
    let script = format!(
        "$s = New-Object -ComObject WScript.Shell
foreach ($p in @(([Environment]::GetFolderPath('Desktop') + '\\Velora Terminal.lnk'), ($env:APPDATA + '\\Microsoft\\Windows\\Start Menu\\Programs\\Velora Terminal.lnk'))) {{
  $l = $s.CreateShortcut($p)
  $l.TargetPath = $env:LOCALAPPDATA + '\\Microsoft\\WindowsApps\\wt.exe'
  $l.Arguments = '-p \"Velora Terminal\" \"{exe}\"'
  $l.WorkingDirectory = $env:USERPROFILE + '\\rust-practice'
  $l.IconLocation = '{}' + ',0'
  $l.Save()
}}",
        icon.display(),
        exe = crate::setup::exe().display()
    );
    // -EncodedCommand takes the script as UTF-16 in base64, so no quotes get lost on the way.
    let utf16: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    // No console of its own. "-WindowStyle Hidden" would minimise the terminal window Velora is in.
    use std::os::windows::process::CommandExt;
    let mut powershell = Command::new("powershell");
    powershell
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .args(["-NoProfile", "-EncodedCommand", &crate::base64(&utf16)])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if wait {
        let _ = powershell.status();
    } else {
        let _ = powershell.spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_a_sixel_and_an_icon() {
        let six = sixel(&pixels("default", 40), 40, 10);
        assert!(six.starts_with("\x1bP0;1;0q\"1;1;40;50") && six.ends_with("\x1b\\"));
        let made = blocks(&pixels("default", 60), 60, 6);
        assert_eq!(made.chars().filter(|c| " ▘▝▀▖▌▞▛▗▚▐▜▄▙▟█".contains(*c)).count(), 18, "{made:?}");
        let ico = ico("dark");
        assert_eq!(&ico[..6], &[0, 0, 1, 0, 5, 0]);
        assert_eq!(colours("dark").2, [28, 28, 28]); // a white tile gets a dark mark
        assert_eq!((colours("default").0, colours("dev").0), (BROWN, [78, 80, 88])); // only dev is grey
    }

    #[test]
    fn draws_the_community_logo() {
        let logo = community_pixels("default", 64);
        let at = |x: usize, y: usize| logo[y * 64 + x];
        assert_eq!([at(32, 22), at(32, 44), at(16, 26), at(47, 26)], [[245, 230, 200, 255]; 4]); // the heads and a body
        assert_eq!(at(32, 8), [59, 36, 22, 255]); // the tile
    }

    #[test]
    fn draws_the_prompt_and_shrinks_a_picture() {
        let logo = pixels("default", 64);
        let at = |x: usize, y: usize| logo[y * 64 + x];
        let [tile, between, letters, _] = code_colours("default").map(|c| c.map(i32::from));
        assert_eq!(at(9, 32), [20, 11, 7, 255]); // between the arms: the tile
        // Inside the ">" are both letters and the colour between them.
        let near = |want: [i32; 3]| (24..40).any(|x| (28..36).any(|y| (0..3).all(|i| (at(x, y)[i] as i32 - want[i]).abs() < 40)));
        assert!(near(between) && near(letters) && !near(tile));
        assert_eq!(pixels("default", 16)[8 * 16 + 8][..3], [238, 133, 90]); // too small for letters: plain
        assert_eq!(at(0, 0)[3], 0); // outside the round corner
        // A picture that is red (blue, green, red, solid) on the left and see-through on the right.
        let picture: Vec<u8> = (0..PICTURE * PICTURE).flat_map(|i| if i % PICTURE < PICTURE / 2 { [0, 0, 255, 255] } else { [0; 4] }).collect();
        for size in [16, 40, 300] {
            let small = resize(&picture, size);
            assert_eq!((small.len(), small[0], small[size - 1][3]), (size * size, [255, 0, 0, 255], 0));
        }
    }
}
