//! The safety scan for zips from the community. It unpacks a zip into its own folder (running nothing),
//! reads every file for things dangerous programs do, and asks Windows Defender too.
//! It finds the known tricks; it can't prove that code is safe, so it never says "100% safe".

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::json;

use crate::App;
use crate::commands::{NO_ZIP, ZIP_PROGRAMS, data_dir, tar};
use crate::ui::{ACCENT, BLUE, ERROR};

const MAX_ZIP: u64 = 25 * 1024 * 1024; // GitHub's own limit for a zip in an issue
const MAX_UNPACKED: u64 = 100 * 1024 * 1024;
const MAX_FILES: usize = 2000;

#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub(crate) enum Level {
    Safe,
    Careful, // it does something worth knowing, like using the internet
    Blocked,
}

#[derive(Debug, Default)]
pub(crate) struct Report {
    pub(crate) found: Vec<(Level, String)>,
    pub(crate) defender: bool, // Windows Defender looked at it too
}

impl Report {
    pub(crate) fn level(&self) -> Level {
        self.found.iter().map(|(level, _)| *level).fold(Level::Safe, |a, b| if b > a { b } else { a })
    }

    fn add(&mut self, level: Level, file: &str, what: &str) {
        let line = format!("{file}: {what}");
        if !self.found.iter().any(|(_, old)| *old == line) {
            self.found.push((level, line));
        }
    }

    /// The result in one line.
    pub(crate) fn title(&self) -> &'static str {
        match self.level() {
            Level::Safe => "✓ No known dangers found",
            Level::Careful => "! No known dangers, but look at what it does first",
            Level::Blocked => "x Blocked: this looks dangerous",
        }
    }
}

/// A zip that was unpacked to look at. Its folder is deleted when this goes away.
pub(crate) struct Unpacked {
    pub(crate) dir: PathBuf,
    pub(crate) report: Report,
}

impl Drop for Unpacked {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Things no normal project does: (the text, in small letters and with \ for /, what it means).
const BLOCKED: &[(&str, &str)] = &[
    ("-encodedcommand", "runs a hidden PowerShell command"),
    ("-enc ", "runs a hidden PowerShell command"),
    ("frombase64string", "unpacks hidden code"),
    ("downloadstring", "downloads code and runs it"),
    ("downloadfile(", "downloads a file in a hidden way"),
    ("invoke-expression", "runs text as code (Invoke-Expression)"),
    ("|iex", "runs text as code (Invoke-Expression)"),
    ("| iex", "runs text as code (Invoke-Expression)"),
    ("iex (", "runs text as code (Invoke-Expression)"),
    ("iex(", "runs text as code (Invoke-Expression)"),
    ("exec(base64", "runs hidden code"),
    ("exec(zlib", "runs hidden code"),
    ("exec(marshal", "runs hidden code"),
    ("marshal.loads", "runs hidden code"),
    ("exec(requests", "downloads code and runs it"),
    ("exec(urlopen", "downloads code and runs it"),
    ("exec(urllib", "downloads code and runs it"),
    ("-mppreference", "changes Windows Defender"),
    ("disableantispyware", "turns off Windows Defender"),
    ("currentversion\\run", "starts itself with Windows"),
    ("start menu\\programs\\startup", "starts itself with Windows"),
    ("crontab ", "starts itself later (cron)"),
    ("\\launchagents", "starts itself with your Mac"),
    ("\\launchdaemons", "starts itself with your Mac"),
    (".config\\autostart", "starts itself with Linux"),
    ("systemctl enable", "starts itself with Linux"),
    (">> ~\\.bashrc", "changes what every terminal starts with"),
    (">> ~\\.zshrc", "changes what every terminal starts with"),
    ("\\dev\\tcp\\", "lets someone else control your computer"),
    ("find-generic-password", "reads your saved passwords"),
    ("rm -rf ~", "deletes your files"),
    ("rm -rf $home", "deletes your files"),
    ("mkfs", "erases your disk"),
    ("schtasks", "starts itself later (scheduled task)"),
    ("register-scheduledtask", "starts itself later (scheduled task)"),
    ("new-service", "installs a Windows service"),
    ("vssadmin", "deletes your backups"),
    ("rm -rf \\", "deletes everything"),
    ("remove-item c:\\", "deletes your files"),
    ("format c:", "erases your disk"),
    ("user data\\default", "reads your browser's data"),
    ("\\login data", "reads your saved passwords"),
    ("logins.json", "reads your saved passwords"),
    ("key4.db", "reads your saved passwords"),
    ("cookies.sqlite", "reads your browser's cookies"),
    ("cryptunprotectdata", "unlocks saved passwords"),
    ("discord\\local storage", "steals Discord accounts"),
    ("leveldb", "reads your browser's or Discord's data"),
    ("wallet.dat", "looks for crypto wallets"),
    ("metamask", "looks for crypto wallets"),
    (".ssh\\", "reads your SSH keys"),
    ("id_rsa", "reads your SSH keys"),
    (".aws\\credentials", "reads your cloud passwords"),
    (".codex\\auth", "reads your ChatGPT login"),
    (".claude\\.credentials", "reads your Claude login"),
    (".git-credentials", "reads your GitHub login"),
    ("discord.com\\api\\webhooks", "sends data to a Discord webhook"),
    ("discordapp.com\\api\\webhooks", "sends data to a Discord webhook"),
    ("api.telegram.org\\bot", "sends data to a Telegram bot"),
    ("setwindowshookex", "can record what you type"),
    ("getasynckeystate", "can record what you type"),
    ("createremotethread", "gets into other programs"),
    ("virtualallocex", "gets into other programs"),
    ("-----begin openssh private key", "has a private key in it"),
    ("-----begin rsa private key", "has a private key in it"),
    ("-----begin private key", "has a private key in it"),
    ("github_pat_", "has a GitHub token in it"),
    ("ghp_", "has a GitHub token in it"),
    ("sk-ant-", "has an AI key in it"),
    ("sk-proj-", "has an AI key in it"),
];

/// Normal things that are still good to know.
const CAREFUL: &[(&str, &str)] = &[
    ("tcpstream", "uses the internet"),
    ("udpsocket", "uses the internet"),
    ("reqwest", "uses the internet"),
    ("ureq", "uses the internet"),
    ("import requests", "uses the internet"),
    ("urllib", "uses the internet"),
    ("http.client", "uses the internet"),
    ("import socket", "uses the internet"),
    ("aiohttp", "uses the internet"),
    ("invoke-webrequest", "uses the internet"),
    ("invoke-restmethod", "uses the internet"),
    ("net.webclient", "uses the internet"),
    ("curl", "uses the internet"),
    ("| sh ", "runs text as a command"),
    ("| bash", "runs text as a command"),
    ("process::command", "starts other programs"),
    ("command::new", "starts other programs"),
    ("subprocess", "starts other programs"),
    ("os.system", "starts other programs"),
    ("os.popen", "starts other programs"),
    ("start-process", "starts other programs"),
    ("remove_file", "deletes files"),
    ("remove_dir", "deletes files"),
    ("os.remove", "deletes files"),
    ("os.unlink", "deletes files"),
    ("rmtree", "deletes files"),
    ("remove-item", "deletes files"),
    ("unsafe {", "has unsafe Rust code"),
    ("ctypes", "talks to Windows directly"),
    ("extern \"system\"", "talks to Windows directly"),
    ("winreg", "uses the Windows registry"),
    ("hkcu:", "uses the Windows registry"),
    ("hklm:", "uses the Windows registry"),
    ("pynput", "can read your keyboard and mouse"),
    ("base64", "packs or unpacks hidden text (base64)"),
    ("eval(", "runs text as code"),
    ("exec(", "runs text as code"),
    ("__import__", "loads code in an unusual way"),
    ("proc-macro = true", "runs code while it builds"),
    ("git = \"", "gets a crate from outside crates.io"),
    ("git+http", "gets a package from outside PyPI"),
    ("os.environ", "reads your computer's settings"),
    ("env::var", "reads your computer's settings"),
];

/// Files that are already built, or can't be looked into.
const PROGRAMS: &[&str] = &[
    "exe", "dll", "scr", "com", "msi", "msix", "appx", "sys", "cpl", "pif", "lnk", "url", "vbs", "vbe", "jse", "wsf", "wsh", "hta", "jar", "reg", "pyd", "pyc", "pyz", "so", "dylib",
    "lib", "rlib", "obj", "o", "node", "pth", "zip", "7z", "rar", "gz", "tar", "xz", "iso", "img", "whl", "crate", "docm", "xlsm",
];
const SCRIPTS: &[&str] = &["ps1", "psm1", "bat", "cmd", "sh"];
/// Files that only get drawn or played. (An .svg is text, so it is read like code.)
const MEDIA: &[&str] = &["png", "jpg", "jpeg", "gif", "bmp", "ico", "webp", "wav", "mp3", "ogg", "flac", "mp4", "ttf", "otf", "woff", "woff2"];
const SECRETS: &[&str] = &["pem", "pfx", "p12", "key", "kdbx"];

/// Looks for the tricks above in one file's text.
pub(crate) fn check_text(file: &str, text: &str, report: &mut Report) {
    let small = text.to_lowercase().replace('/', "\\").replace("\\\\", "\\").replace('`', ""); // PowerShell ignores a `
    BLOCKED.iter().filter(|(word, _)| small.contains(word)).for_each(|(_, what)| report.add(Level::Blocked, file, what));
    CAREFUL.iter().filter(|(word, _)| small.contains(word)).for_each(|(_, what)| report.add(Level::Careful, file, what));
    // Letters that make code look different from what it does ("Trojan Source").
    if text.contains(|c| matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')) {
        report.add(Level::Blocked, file, "has invisible letters that hide what the code does");
    }
    let long = |word: &str| word.len() > 1000 && word.chars().all(|c| c.is_ascii_alphanumeric() || "+/=\\_-".contains(c));
    if text.split(|c: char| c.is_whitespace() || "\"'(),;".contains(c)).any(long) {
        report.add(Level::Careful, file, "has a very long block of unreadable text");
    }
}

/// Is this a name that stays inside the folder, without tricks?
fn good_path(path: &str) -> bool {
    let reserved = |part: &str| ["con", "prn", "aux", "nul"].contains(&part.split('.').next().unwrap_or("").to_lowercase().as_str());
    !path.is_empty()
        && path.len() < 200
        && path.trim_end_matches('/').split('/').all(|part| {
            let letters = part.chars().all(|c| c.is_alphanumeric() || " ._-()+@[],=#'".contains(c));
            !part.is_empty() && !part.starts_with(' ') && !part.ends_with(['.', ' ']) && !reserved(part) && letters
        })
}

/// Reads tar's list of a zip ("-rw-r--r--  0 0  0  12 Dec 22 10:00 name") before anything is unpacked.
/// `size` is the column with a file's size.
fn check_list(list: &str, names: &str, size: usize) -> Result<(), String> {
    let bytes: u64 = list.lines().filter_map(|line| line.split_whitespace().nth(size)?.parse::<u64>().ok()).sum();
    if names.lines().count() > MAX_FILES {
        return Err(format!("it has more than {MAX_FILES} files"));
    }
    if bytes > MAX_UNPACKED {
        return Err("it is too big when it's unpacked".into());
    }
    if list.lines().any(|line| !line.starts_with(['-', 'd'])) {
        return Err("it has links to other places in it".into());
    }
    match names.lines().find(|name| !good_path(name)) {
        Some(name) => Err(format!("it has a file with a strange name: {}", name.chars().filter(|c| !c.is_control()).take(60).collect::<String>())),
        None => Ok(()),
    }
}

fn check_tar_list(zip: &Path) -> Result<(), String> {
    let list = |how: &str| {
        let out = tar().arg(how).arg(zip).output().map_err(|e| e.to_string())?;
        if out.status.success() { Ok(String::from_utf8_lossy(&out.stdout).to_string()) } else { Err("the zip is broken".to_string()) }
    };
    check_list(&list("-tvf")?, &list("-tf")?, 4)
}

/// Unpacks a zip into a folder of its own and checks everything in it. Nothing in it is run.
pub(crate) fn unpack(zip: &Path) -> Result<Unpacked, String> {
    let size = std::fs::metadata(zip).map_err(|_| "that file isn't there".to_string())?.len();
    if size > MAX_ZIP {
        return Err("it is bigger than 25 MB".into());
    }
    if !std::fs::read(zip).is_ok_and(|bytes| bytes.starts_with(b"PK")) {
        return Err("it isn't a zip file".into());
    }
    if ZIP_PROGRAMS {
        let unzip = |how: &str| {
            let out = Command::new("unzip").arg(how).arg(zip).stdin(Stdio::null()).output().map_err(|_| NO_ZIP.to_string())?;
            if out.status.success() { Ok(String::from_utf8_lossy(&out.stdout).to_string()) } else { Err("the zip is broken".to_string()) }
        };
        // Two lines about the zip itself come first, and one with the total last.
        let (list, names) = (unzip("-Zs")?, unzip("-Z1")?);
        let lines: Vec<&str> = list.lines().skip(2).collect();
        let files = &lines[..lines.len().saturating_sub(1)];
        if files.len() != names.lines().count() {
            return Err("the zip is broken".into());
        }
        check_list(&files.join("\n"), &names, 3)?;
    } else {
        check_tar_list(zip)?;
    }

    static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let count = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = data_dir().join("scan").join(format!("{}-{count}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut unpacked = Unpacked { dir: dir.clone(), report: Report::default() };
    let done = if ZIP_PROGRAMS {
        Command::new("unzip").arg("-q").arg(zip).arg("-d").arg(&dir).stdin(Stdio::null()).output()
    } else {
        tar().arg("-xf").arg(zip).arg("-C").arg(&dir).output()
    };
    let done = done.map_err(|e| e.to_string())?;
    if !done.status.success() {
        return Err(if crate::os::WINDOWS { "the zip is broken, or Windows Defender stopped it" } else { "the zip is broken" }.into());
    }
    check_folder(&dir, &dir, &mut unpacked.report)?;
    match defender(zip) {
        Some(true) => unpacked.report.defender = true,
        Some(false) => unpacked.report.add(Level::Blocked, "Windows Defender", "found a virus in it"),
        None => {}
    }
    unpacked.report.found.sort_by_key(|(level, _)| std::cmp::Reverse(*level as u8)); // the worst first
    Ok(unpacked)
}

fn check_folder(top: &Path, folder: &Path, report: &mut Report) -> Result<(), String> {
    for entry in std::fs::read_dir(folder).map_err(|e| e.to_string())?.flatten() {
        let path = entry.path();
        let shown = path.strip_prefix(top).unwrap_or(&path).display().to_string().replace('\\', "/");
        let name = entry.file_name().to_string_lossy().to_lowercase();
        let ending = name.rsplit_once('.').map_or("", |(_, ending)| ending);
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        if kind.is_symlink() {
            report.add(Level::Blocked, &shown, "is a link to another place");
            continue;
        }
        if kind.is_dir() {
            match name.as_str() {
                ".cargo" => report.add(Level::Blocked, &shown, "changes what cargo runs"),
                ".git" => report.add(Level::Blocked, &shown, "has git's hidden files in it"),
                ".vscode" => report.add(Level::Careful, &shown, "changes what VS Code does in this folder"),
                _ => {}
            }
            check_folder(top, &path, report)?;
            continue;
        }
        if PROGRAMS.contains(&ending) {
            report.add(Level::Blocked, &shown, "is a file that can't be checked (a built program, or a packed file)");
            continue;
        }
        if name.starts_with(".env") || SECRETS.contains(&ending) || name == "credentials.json" {
            report.add(Level::Blocked, &shown, "looks like a file with passwords or keys");
            continue;
        }
        if name == "build.rs" || name == "setup.py" {
            report.add(Level::Careful, &shown, "runs code while it builds");
        }
        if SCRIPTS.contains(&ending) {
            report.add(Level::Careful, &shown, "is a script");
        }
        // Windows Defender may have taken the file away just now: then it can't be read.
        let Ok(bytes) = std::fs::read(&path) else {
            report.add(Level::Blocked, &shown, "can't be read (Windows Defender may have stopped it)");
            continue;
        };
        if bytes.starts_with(b"MZ") && std::str::from_utf8(&bytes).is_err() {
            report.add(Level::Blocked, &shown, "is a hidden program");
        } else if !MEDIA.contains(&ending) {
            match String::from_utf8(bytes) {
                Ok(text) => check_text(&shown, &text, report),
                Err(bad) => {
                    report.add(Level::Careful, &shown, "isn't normal text, so it's hard to check");
                    // Text saved another way (UTF-16) still gets read.
                    let text: String = bad.as_bytes().iter().filter(|byte| **byte != 0).map(|byte| *byte as char).collect();
                    check_text(&shown, &text, report);
                }
            }
        }
    }
    Ok(())
}

/// Windows Defender's own look: true for clean, false for a virus, None if it can't be asked.
fn defender(zip: &Path) -> Option<bool> {
    let program = PathBuf::from(std::env::var_os("ProgramFiles")?).join(r"Windows Defender\MpCmdRun.exe");
    let zip = std::path::absolute(zip).ok()?;
    let out = Command::new(program).args(["-Scan", "-ScanType", "3", "-DisableRemediation", "-File"]).arg(zip).stdin(Stdio::null()).output().ok()?;
    let said = String::from_utf8_lossy(&out.stdout).to_lowercase();
    match out.status.code()? {
        0 => Some(true),
        2 if !said.contains("hr = ") => Some(false),
        _ => None, // it's off, or another antivirus is in charge
    }
}

/// The file's fingerprint (SHA-256): it changes when anything in the file changes.
pub(crate) fn sha256(file: &Path) -> Option<String> {
    let out = if crate::os::WINDOWS {
        Command::new("certutil").arg("-hashfile").arg(file).arg("SHA256").stdin(Stdio::null()).output().ok()?
    } else {
        // "hash  file": reading the file as input, its name isn't in there.
        let program: &[&str] = if crate::os::MAC { &["shasum", "-a", "256"] } else { &["sha256sum"] };
        Command::new(program[0]).args(&program[1..]).stdin(std::fs::File::open(file).ok()?).output().ok()?
    };
    let text = String::from_utf8_lossy(&out.stdout).to_lowercase();
    text.lines().map(|line| line.trim_end_matches('-').replace(' ', "").trim().to_string()).find(|line| line.len() == 64 && line.chars().all(|c| c.is_ascii_hexdigit()))
}

/// velora --scan FILE KIND: the same scan for the check on GitHub, with the result as JSON.
pub(crate) fn scan_for_github(file: &str, kind: &str) {
    let zip = Path::new(file);
    let result = unpack(zip).and_then(|mut unpacked| {
        let kind = crate::community::Tab::from_name(kind).ok_or("the kind has to be project, plugin or extension")?;
        crate::community::check_kind(&mut unpacked, kind)?;
        let level = ["safe", "careful", "blocked"][unpacked.report.level() as usize];
        let found: Vec<&String> = unpacked.report.found.iter().map(|(_, line)| line).collect();
        Ok(json!({"level": level, "found": found, "defender": unpacked.report.defender, "sha256": sha256(zip), "language": crate::community::language(&unpacked.dir, kind)}))
    });
    println!("{}", result.unwrap_or_else(|why| json!({"level": "blocked", "found": [why], "defender": false, "sha256": null})));
}

impl App {
    /// scan ZIP: looks at any zip, without keeping or running anything from it.
    pub(crate) fn scan_file(&mut self, zip: &Path) {
        match unpack(zip) {
            Ok(unpacked) => {
                let report = &unpacked.report;
                self.say(report.title(), if report.level() == Level::Blocked { ERROR } else { ACCENT });
                for (level, line) in report.found.iter().take(20) {
                    self.say(&format!("  {line}"), if *level == Level::Blocked { ERROR } else { BLUE });
                }
                if report.found.len() > 20 {
                    self.say(&format!("  and {} more", report.found.len() - 20), BLUE);
                }
                if crate::os::WINDOWS {
                    self.say(if report.defender { "Windows Defender found nothing." } else { "Windows Defender couldn't check it." }, ACCENT);
                }
                self.say("A scan can miss things: only run code from people you trust.", ACCENT);
            }
            Err(why) => self.say(&format!("x I can't scan this zip: {why}."), ERROR),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level(text: &str) -> Level {
        let mut report = Report::default();
        check_text("a.txt", text, &mut report);
        report.level()
    }

    #[test]
    fn finds_dangerous_code() {
        assert_eq!(level("fn main() { println!(\"Hello, world!\"); }"), Level::Safe);
        assert_eq!(level("import requests\nprint(1)"), Level::Careful);
        for bad in [
            "powershell -EncodedCommand AAAA",
            "I`E`X (New-Object Net.WebClient)",
            "open(os.environ['APPDATA'] + '/Discord/Local Storage/x')",
            "let hook = \"https://discord.com/api/webhooks/1/x\";",
            "std::fs::read(home.join(\".ssh/id_ed25519\"))",
            "Google\\\\Chrome\\\\User Data\\\\Default\\\\Login Data",
            "exec(base64.b64decode('eA=='))",
            "if access { \u{202e} }",
        ] {
            assert_eq!(level(bad), Level::Blocked, "{bad}");
        }
    }

    #[test]
    fn stops_zips_that_leave_their_folder() {
        // unzip's list has the size one place earlier.
        assert!(check_list("-rw-rw-rw-  2.0 unx  3 bX defN 26-Dec-22 20:21 a/x y.txt", "a/x y.txt", 3).is_ok());
        assert!(check_list("-rw-rw-rw-  2.0 unx  999999999 bX defN 26-Dec-22 20:21 a", "a", 3).is_err());
        for bad in ["../x.txt", "/x.txt", "C:/x.txt", "a/../../b", "a\\..\\b", "a&calc.txt", "nul.txt", "a//b", "x."] {
            assert!(!good_path(bad), "{bad}");
        }
        assert!(good_path("hello/src/main.rs") && good_path("hello/") && good_path("hello/.gitignore"));
        assert!(check_list("lrwxr-xr-x 0 0 0 0 Dec 22 10:00 a -> b", "a", 4).is_err());
        assert!(check_list("-rw-r--r-- 0 0 0 999999999 Dec 22 10:00 a", "a", 4).is_err());
    }

    #[test]
    fn scans_a_real_zip() {
        let top = std::env::temp_dir().join(format!("velora-scan-{}", std::process::id()));
        let project = top.join("hello");
        std::fs::create_dir_all(project.join("src")).unwrap();
        std::fs::write(project.join("Cargo.toml"), "[package]\nname = \"hello\"\n").unwrap();
        std::fs::write(project.join("src/main.rs"), "fn main() {}\n").unwrap();
        let zip = top.join("hello.zip");
        crate::commands::zip_folder(&project, &zip).unwrap();
        let unpacked = unpack(&zip).unwrap();
        assert_eq!(unpacked.report.level(), Level::Safe, "{:?}", unpacked.report);
        assert!(unpacked.dir.join("hello/src/main.rs").exists());
        let dir = unpacked.dir.clone();
        drop(unpacked);
        assert!(!dir.exists());
        assert_eq!(sha256(&zip).unwrap().len(), 64);
        std::fs::write(project.join("helper.exe"), "MZ").unwrap();
        std::fs::write(project.join(".env"), "KEY=1").unwrap();
        crate::commands::zip_folder(&project, &zip).unwrap();
        assert_eq!(unpack(&zip).unwrap().report.found.iter().filter(|(level, _)| *level == Level::Blocked).count(), 2);
        assert!(unpack(&project.join("Cargo.toml")).is_err());
        std::fs::remove_dir_all(top).unwrap();
    }
}
