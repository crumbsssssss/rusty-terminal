//! Python mode: the same short commands as rust mode, but for Python projects. It has its own command
//! list and never runs cargo, and rust mode never runs these. Each project keeps its packages in its
//! own .venv folder, so projects don't change each other or the computer's Python.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

use crate::commands::Action;

/// The commands of python mode: (name, what to type after it, what it does).
pub(crate) const COMMANDS: &[(&str, &str, &str)] = &[
    ("new", "NAME", "Make a new Python project"),
    ("run", "FILE", "Start your program (main.py if you don't name a file)"),
    ("check", "", "Look for typing mistakes without running"),
    ("test", "", "Run your tests"),
    ("add", "PACKAGE", "Add a package to this project only, e.g. add requests"),
    ("remove", "PACKAGE", "Take a package out of this project"),
    ("install", "", "Get every package requirements.txt lists"),
    ("packages", "", "Show this project's packages"),
    ("version", "", "Show your Python version"),
    ("python", "FILE", "Run Python itself, with this project's packages"),
    ("pip", "WORDS", "Python's package tool, for this project"),
    ("rust", "", "Go to rust mode"),
];

pub(crate) const HELP: &[&str] = &[
    "Python projects:",
    "  new NAME          make a new project, e.g. new hello",
    "  run               start main.py (run FILE.py for another file)",
    "  check  test       look for typing mistakes, or run your tests",
    "Packages (each project has its own):",
    "  add PACKAGE       add one           remove PACKAGE   take one out",
    "  install           get everything in requirements.txt",
    "  packages          show what this project has",
    "Python itself:",
    "  version           show your Python version",
    "  python  pip       run them with this project's packages",
    "  rust              go to rust mode (Shift+Tab goes round)",
];

/// Which Python this computer has, once it was found.
static FOUND: Mutex<Option<&'static str>> = Mutex::new(None);

/// "python" or "py". Windows has a fake python that only opens the Store, so ask for the version.
pub(crate) fn program() -> Option<&'static str> {
    let mut found = FOUND.lock().unwrap_or_else(|e| e.into_inner());
    if found.is_none() {
        *found = ["python", "py"].into_iter().find(|name| {
            let out = Command::new(name).arg("--version").stdin(Stdio::null()).stderr(Stdio::null()).output();
            out.is_ok_and(|out| out.stdout.starts_with(b"Python 3"))
        });
    }
    *found
}

pub(crate) const MISSING: &str = "Python isn't on this computer. Get it from https://www.python.org/downloads/ and tick \"Add python.exe to PATH\".";

/// The .py files right in this folder.
fn files(folder: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    entries.map(|entry| entry.file_name().to_string_lossy().to_string()).filter(|name| name.ends_with(".py")).collect()
}

/// A Python project: it has Python code, or the files Python's tools use.
pub(crate) fn is_project(folder: &Path) -> bool {
    !files(folder).is_empty() || ["requirements.txt", "pyproject.toml", ".venv"].iter().any(|name| folder.join(name).exists())
}

/// A Rust project: cargo looks for Cargo.toml here and in the folders above.
fn in_rust_project(folder: &Path) -> bool {
    folder.ancestors().any(|dir| dir.join("Cargo.toml").exists())
}

/// Rust mode's own check: a cargo command in a Python project. Gives the line to show instead.
pub(crate) fn not_rust(cmd: &str, folder: &Path) -> Option<&'static str> {
    let needs_project = ["run", "build", "release", "check", "test", "bench", "fmt", "clippy", "clean", "doc", "add", "remove", "tree"];
    (needs_project.contains(&cmd) && !in_rust_project(folder) && is_project(folder)).then_some("This is a Python project. Type python to go to python mode, then try again.")
}

/// 'text' for PowerShell, which writes a ' inside as ''.
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// Turns a line typed in python mode into an Action.
pub(crate) fn parse(input: &str, folder: &Path) -> Action {
    let input = input.trim();
    let (word, arg) = input.split_once(' ').map_or((input, ""), |(word, arg)| (word, arg.trim()));
    let cmd = word.strip_prefix('/').unwrap_or(word);
    let say = |text: &str| Action::Say(text.to_string());
    match cmd {
        "new" if arg.is_empty() => return Action::Usage("new NAME   e.g. new hello"),
        "new" => return Action::NewPython(arg.to_string()),
        "python" | "pythonmode" if arg.is_empty() => return Action::Python,
        "run" | "check" | "test" | "add" | "remove" | "install" | "packages" | "version" | "python" | "py" | "pip" => {}
        // cargo's other shortcuts mean nothing here. (git and pwd work everywhere.)
        _ if crate::commands::is_rust_only(cmd) => return Action::Say(format!("{cmd} is a Rust command. Type rust to go to rust mode.")),
        _ => return crate::commands::parse(input),
    }
    let Some(python) = program() else { return say(MISSING) };
    let own = r".\.venv\Scripts\python.exe";
    let has_own = folder.join(own).exists();
    // -u and UTF8: output shows at once, and emoji work.
    let python = format!("$env:PYTHONUNBUFFERED='1'; $env:PYTHONUTF8='1'; & {}", quoted(if has_own { own } else { python }));
    match cmd {
        "version" => return Action::Shell(format!("{python} --version")),
        "python" | "py" => return Action::Shell(format!("{python} {arg}")),
        _ => {}
    }
    if folder.join("Cargo.toml").exists() && !is_project(folder) {
        return say("This is a Rust project. Type rust to go to rust mode, then try again.");
    }
    if !is_project(folder) {
        return say("There's no Python project here. Make one with new NAME, or go into one with cd NAME.");
    }
    // `pip install X` is the same as `add X`: into this project, not the whole computer.
    let (cmd, arg) = match (cmd, arg.split_once(' ').unwrap_or((arg, ""))) {
        ("pip", ("install", rest)) if rest.starts_with("-r ") => ("install", ""),
        ("pip", ("install", rest)) if !rest.starts_with('-') => ("add", rest.trim()),
        _ => (cmd, arg),
    };
    let make_own = format!("if (!(Test-Path {own})) {{ 'Making this project''s own package folder (.venv)...'; {python} -m venv .venv }}; & {own} -m pip");
    let packages: Vec<&str> = arg.split_whitespace().collect();
    let odd = packages.iter().any(|name| !name.starts_with(|c: char| c.is_ascii_alphanumeric()) || !name.chars().all(|c| c.is_ascii_alphanumeric() || "._-[]=<>~!,".contains(c)));
    Action::Shell(match cmd {
        "run" => {
            let files = files(folder);
            let (file, rest) = match arg.split_once(' ').unwrap_or((arg, "")) {
                (first, rest) if first.ends_with(".py") => (first.to_string(), rest),
                _ if files.iter().any(|name| name == "main.py") => ("main.py".into(), arg),
                _ if files.len() == 1 => (files[0].clone(), arg),
                _ => return say("There's no main.py here. Say which file: run FILE.py"),
            };
            format!("{python} {} {rest}", quoted(&file)).trim_end().to_string()
        }
        "check" => format!(r"{python} -m compileall -q -x '[\\/]\.venv[\\/]' .; if ($LASTEXITCODE) {{ exit 1 }} else {{ 'No typing mistakes found.' }}"),
        "test" if folder.join(r".venv\Lib\site-packages\pytest").exists() => format!("{python} -m pytest {arg}").trim_end().to_string(),
        "test" => format!("{python} -m unittest {arg}").trim_end().to_string(),
        "add" | "remove" if packages.is_empty() => return Action::Usage(if cmd == "add" { "add PACKAGE   e.g. add requests" } else { "remove PACKAGE   e.g. remove requests" }),
        "add" | "remove" if odd => return say("That doesn't look like a package name. Use it like this: add requests"),
        "add" => {
            let names = packages.iter().map(|name| quoted(name)).collect::<Vec<_>>();
            // Then note it in requirements.txt, unless it's in there already.
            format!(
                "{make_own} install --disable-pip-version-check {}; if ($LASTEXITCODE) {{ exit 1 }}; foreach ($p in {}) {{ if (!(Test-Path requirements.txt) -or @(Get-Content requirements.txt) -notcontains $p) {{ Add-Content requirements.txt $p }} }}",
                names.join(" "),
                names.join(",")
            )
        }
        "remove" if !has_own => return say("This project has no packages yet."),
        "remove" => {
            let names = packages.join(" ");
            let any = packages.iter().map(|name| name.replace('.', r"\.")).collect::<Vec<_>>().join("|");
            format!(
                r"& {own} -m pip uninstall -y {names}; if ($LASTEXITCODE) {{ exit 1 }}; if (Test-Path requirements.txt) {{ $left = @(Get-Content requirements.txt | Where-Object {{ $_ -notmatch '^({any})\s*([\[=<>~!;]|$)' }}); Set-Content requirements.txt $left }}"
            )
        }
        "install" if !folder.join("requirements.txt").exists() => return say("There's no requirements.txt here, so there's nothing to get."),
        "install" => format!("{make_own} install --disable-pip-version-check -r requirements.txt"),
        "packages" if !has_own => return say("This project has no packages yet. Add one with add PACKAGE."),
        "packages" => format!("& {own} -m pip list --disable-pip-version-check"),
        _ => format!("{python} -m pip {arg}"),
    })
}

/// new NAME: a folder with a main.py. The .venv is made by the first `add`, as it takes a while.
pub(crate) fn new_project(name: &str) -> Result<(), String> {
    let good = name.starts_with(|c: char| c.is_ascii_alphanumeric()) && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !good {
        return Err("Use letters, numbers, - and _ in the name, e.g. new hello".into());
    }
    let folder = PathBuf::from(name);
    std::fs::create_dir(&folder).map_err(|e| if folder.exists() { format!("There's already a folder called {name}.") } else { e.to_string() })?;
    std::fs::write(folder.join("main.py"), "print(\"Hello, world!\")\n").map_err(|e| e.to_string())?;
    std::fs::write(folder.join(".gitignore"), ".venv/\n__pycache__/\n").map_err(|e| e.to_string())
}

/// `  File "main.py", line 4` in an error: ("main.py", "main.py:4").
pub(crate) fn place_in(text: &str) -> Option<(String, String)> {
    let (path, rest) = text.trim_start().strip_prefix("File \"")?.split_once("\", line ")?;
    let line: String = rest.chars().take_while(char::is_ascii_digit).collect();
    (!line.is_empty() && !path.starts_with('<')).then(|| (path.to_string(), format!("{path}:{line}")))
}

/// "ValueError: bad number" is Python's own error line: gives "ValueError".
pub(crate) fn error_name(line: &str) -> Option<&str> {
    let name = line.split(':').next()?.trim_end();
    let word = name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.');
    (word && ["Error", "Exception", "Interrupt"].iter().any(|end| name.ends_with(end))).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str, files: &[&str]) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("velora-python-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        files.iter().for_each(|file| std::fs::write(folder.join(file), "").unwrap());
        folder
    }

    #[test]
    fn python_and_rust_stay_apart() {
        *FOUND.lock().unwrap() = Some("python");
        let shell = |action: Action| if let Action::Shell(line) = action { line } else { panic!("{action:?}") };
        let py = folder("py", &["main.py", "game.py"]);
        let rs = folder("rs", &["Cargo.toml"]);
        // The same words run Python here, and cargo in rust mode.
        assert!(shell(parse("run 5", &py)).ends_with("& 'python' 'main.py' 5"));
        assert!(shell(parse("run game.py", &py)).ends_with("'game.py'"));
        assert_eq!(crate::commands::parse("run 5"), Action::Shell("cargo run 5".into()));
        for line in ["run", "check", "test", "add requests", "pip install requests", "pip list"] {
            assert!(!shell(parse(line, &py)).contains("cargo"), "{line}");
        }
        assert!(shell(parse("pip install requests", &py)).contains(r".\.venv\Scripts\python.exe -m pip install"));
        // In the other language's project, each one says where to go instead of running.
        assert!(matches!(parse("run", &rs), Action::Say(text) if text.contains("Rust project")));
        assert!(not_rust("run", &py).is_some());
        assert!(not_rust("run", &rs).is_none() && not_rust("git", &py).is_none());
        assert!(matches!(parse("clippy", &py), Action::Say(text) if text.contains("Rust command")));
        // Everything else is the same in both.
        assert_eq!(parse("help", &py), Action::Help);
        assert_eq!(parse("git status", &py), Action::Shell("git status".into()));
        assert!(matches!(parse("add x;calc", &py), Action::Say(_)));
        for folder in [py, rs] {
            std::fs::remove_dir_all(folder).unwrap();
        }
    }

    #[test]
    fn reads_python_errors() {
        assert_eq!(place_in("  File \"C:\\x\\main.py\", line 4, in <module>"), Some(("C:\\x\\main.py".into(), "C:\\x\\main.py:4".into())));
        assert_eq!(place_in("  File \"<frozen runpy>\", line 4"), None);
        assert_eq!(error_name("ValueError: bad: number"), Some("ValueError"));
        assert_eq!(error_name("json.decoder.JSONDecodeError: x"), Some("json.decoder.JSONDecodeError"));
        assert_eq!(error_name("No Error"), None);
    }
}
