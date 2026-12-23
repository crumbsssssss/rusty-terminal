//! Python mode: the same short commands as rust mode, but for Python projects. It has its own command
//! list and never runs cargo, and rust mode never runs these. Each project keeps its packages in its
//! own .venv folder, so projects don't change each other or the computer's Python.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

use crate::commands::Action;
use crate::os::{WINDOWS, quoted};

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
    "  print(\"Hello\")    type any line of Python and it runs; names you make stay",
    "  Tab               see every word of Python; type a letter or two to find one",
    "  version           show your Python version",
    "  python  pip       run them with this project's packages",
    "  rust              go to rust mode (Shift+Tab goes round)",
];

/// The Python of a project with its own packages.
const OWN: &str = if WINDOWS { r".\.venv\Scripts\python.exe" } else { "./.venv/bin/python" };

/// Which Python this computer has and its version ("Python 3.13.14"), once it was found.
static FOUND: Mutex<Option<(&'static str, &'static str)>> = Mutex::new(None);

/// Looks for Python: `python` or `py` (`python3` on Linux and macOS), or else in the folders its installer uses (when it isn't on
/// the PATH). Windows has a fake python that only opens the Store, so each one has to say its version.
fn find() -> Option<(&'static str, &'static str)> {
    let mut found = FOUND.lock().unwrap_or_else(|e| e.into_inner());
    if found.is_none() {
        let usual = [("LOCALAPPDATA", r"Programs\Python"), ("LOCALAPPDATA", "Python"), ("ProgramFiles", ""), ("SystemDrive", r"\")];
        let folders = usual.iter().filter_map(|(start, rest)| Some(format!(r"{}\{rest}", std::env::var(start).ok()?)));
        let mut inside: Vec<PathBuf> = folders.flat_map(|folder| std::fs::read_dir(folder).into_iter().flatten().flatten()).map(|entry| entry.path()).collect();
        inside.retain(|path| path.file_name().is_some_and(|name| ["python3", "bin"].iter().any(|start| name.to_string_lossy().to_lowercase().starts_with(start))));
        inside.sort_by_key(|path| std::cmp::Reverse(path.to_string_lossy().len())); // Python313 before Python39
        let usual = inside.into_iter().map(|path| path.join("python.exe")).filter(|path| path.exists()).map(|path| path.display().to_string());
        // A Mac without Apple's developer tools has a python3 that only opens a window to install them.
        let fake = crate::os::MAC
            && crate::os::find("python3").is_some_and(|path| path.starts_with("/usr/bin"))
            && !Command::new("xcode-select").arg("-p").output().is_ok_and(|out| out.status.success());
        let names: &[&str] = if WINDOWS { &["python", "py"] } else if fake { &[] } else { &["python3", "python"] };
        *found = names.iter().map(|name| name.to_string()).chain(usual).find_map(|name| {
            let out = Command::new(&name).arg("--version").stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
            let version = String::from_utf8_lossy(&out.stdout).trim().to_string();
            // Found once and kept until Velora closes, so these two can stay forever.
            version.starts_with("Python 3").then(|| (&*Box::leak(name.into_boxed_str()), &*Box::leak(version.into_boxed_str())))
        });
    }
    *found
}

pub(crate) fn program() -> Option<&'static str> {
    find().map(|(program, _)| program)
}

/// "Python 3.13.14", or None when it isn't here.
pub(crate) fn version() -> Option<&'static str> {
    find().map(|(_, version)| version)
}

/// The Python for this folder: the project's own, with its packages, or the computer's.
pub(crate) fn for_folder(folder: &Path) -> Option<PathBuf> {
    let own = folder.join(OWN);
    if own.exists() { Some(own) } else { program().map(PathBuf::from) }
}

/// Starts the Python that runs the lines you type (python_session.py).
pub(crate) fn session(python: &Path) -> std::io::Result<crate::runner::Running> {
    let mut command = Command::new(python);
    command.args(["-u", "-c", include_str!("python_session.py")]).env("PYTHONUTF8", "1");
    crate::runner::spawn_session(command)
}

/// Is this line Python code, and not a command? `names` are the ones you made (x, after x = 5).
pub(crate) fn is_code(line: &str, names: &[String]) -> bool {
    let letter = |c: char| c.is_alphanumeric() || c == '_';
    let word = &line[..line.find(|c| !letter(c)).unwrap_or(line.len())];
    let after = &line[word.len()..]; // right behind the word, with its spaces
    let rest = after.trim_start();
    if word.is_empty() || word.starts_with(|c: char| c.is_ascii_digit()) {
        // "text", 5 + 5, [1, 2], (1), {}, @name, # note, -5
        return line.starts_with(|c: char| c.is_ascii_digit() || "\"'([{@#~".contains(c)) || (line.starts_with('-') && line[1..].starts_with(|c: char| c.is_ascii_digit() || c == '('));
    }
    let yours = names.iter().any(|name| name == word);
    let function = crate::python_words::WORDS.iter().any(|(name, _, _)| name.strip_suffix('(') == Some(word));
    let command = crate::commands::list(crate::Mode::Python).iter().any(|(name, _, _)| *name == word && !crate::python_words::WORDS.iter().any(|(own, _, _)| own == name));
    let keywords = [
        "for", "while", "if", "elif", "else", "def", "return", "class", "import", "from", "with", "try", "except", "finally", "raise", "assert", "break", "continue", "pass", "lambda", "global", "nonlocal", "yield", "async",
        "await", "not", "True", "False", "None", "print",
    ];
    // f"text", r'text'
    let text = ["f", "r", "b", "rb", "br", "fr", "rf", "u"].contains(&word.to_lowercase().as_str()) && after.starts_with(['"', '\'']);
    let assigned = {
        // x = 5, x += 1, x: int = 5, a, b = 1, 2, x.y = 1, x[0] = 1
        let before = rest.split('=').next().unwrap_or("");
        rest.contains('=') && before.chars().all(|c| letter(c) || " ,.+-*/%&|^:<>!".contains(c)) && (before.is_empty() || !before.starts_with(letter)) && !before.starts_with(['-', '/']) | (rest.starts_with("-=") || rest.starts_with("/=") || rest.starts_with("//="))
    };
    let dotted = after.starts_with('.') && after[1..].starts_with(|c: char| c.is_alphabetic() || c == '_') && (yours || after.contains('('));
    // x + 1, x in y: only for your own names, as `git - x` is something else.
    let sum = ["+ ", "- ", "* ", "/ ", "% ", "** ", "// ", "< ", "> ", "<= ", ">= ", "== ", "!= ", "& ", "| ", "^ ", "in ", "not ", "is ", "and ", "or ", "if ", ", "].iter().any(|sign| rest.starts_with(sign));
    keywords.contains(&word)
        || text
        || after.starts_with(['(', '['])
        || (rest.starts_with('(') && (function || yours))
        || assigned
        || dotted
        || (word == "del" && names.iter().any(|name| rest.starts_with(name.as_str())))
        || (yours && !command && (rest.is_empty() || sum))
}

/// "not like that please" starts like Python, but it's three or more normal words: that's for the AI that is working.
pub(crate) fn sentence(line: &str, names: &[String]) -> bool {
    let words: Vec<&str> = line.split_whitespace().map(|word| word.trim_end_matches([',', '.', '?', '!'])).collect();
    let python = |word: &str| ["import", "from", "del", "assert"].contains(&word) || names.iter().any(|name| name == word);
    words.len() >= 3 && is_code(line, names) && !words.iter().any(|word| python(word)) && words.iter().all(|word| !word.is_empty() && word.chars().all(|c| c.is_alphabetic() || c == '\''))
}

pub(crate) const MISSING: &str = if WINDOWS {
    "Python isn't on this computer. Get it from https://www.python.org/downloads/ and tick \"Add python.exe to PATH\"."
} else {
    "Python isn't on this computer. Get it from https://www.python.org/downloads/"
};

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

/// Turns a line typed in python mode into an Action. `names` are the ones you made in Python.
pub(crate) fn parse(input: &str, folder: &Path, names: &[String]) -> Action {
    let input = input.trim_end().trim_start_matches(['\n', '\r']);
    // Pasted code: its first line says that it's code. Python gets all of it, with its spaces.
    let first = input.split(' ').next().unwrap_or("");
    if input == first && !is_code(input, names) && let Some(mode) = crate::languages::mode_named(first.trim_start_matches('/')) {
        return Action::Go(mode);
    }
    if input.contains('\n') {
        if input.lines().find(|line| !line.trim().is_empty()).is_some_and(|line| is_code(line.trim(), names)) {
            return if program().is_none() { Action::Say(MISSING.into()) } else { Action::PythonCode(input.to_string()) };
        }
        return parse(&input.split_whitespace().collect::<Vec<_>>().join(" "), folder, names);
    }
    let input = input.trim();
    if is_code(input, names) {
        return match input {
            "exit()" | "quit()" => crate::commands::parse("exit"),
            _ if program().is_none() => Action::Say(MISSING.into()),
            _ if input.ends_with(':') => Action::Say("Something has to come after the : on the same line, like for i in range(3): print(i). Or paste the whole code at once".into()),
            _ => Action::PythonCode(input.to_string()),
        };
    }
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
    let own = OWN;
    let has_own = folder.join(own).exists();
    // -u and UTF8: output shows at once, and emoji work.
    let start = if WINDOWS { "$env:PYTHONUNBUFFERED='1'; $env:PYTHONUTF8='1'; &" } else { "PYTHONUNBUFFERED=1 PYTHONUTF8=1" };
    let python = format!("{start} {}", quoted(if has_own { own } else { python }));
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
    let make_own = if WINDOWS {
        format!("if (!(Test-Path {own})) {{ 'Making this project''s own package folder (.venv)...'; {python} -m venv .venv }}; & {own} -m pip")
    } else {
        format!("[ -e {own} ] || {{ echo \"Making this project's own package folder (.venv)...\"; {python} -m venv .venv; }}; {own} -m pip")
    };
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
        "check" if !WINDOWS => format!(r"{python} -m compileall -q -x '[\\/]\.venv[\\/]' . && echo 'No typing mistakes found.'"),
        "check" => format!(r"{python} -m compileall -q -x '[\\/]\.venv[\\/]' .; if ($LASTEXITCODE) {{ exit 1 }} else {{ 'No typing mistakes found.' }}"),
        "test" if has_pytest(folder) => format!("{python} -m pytest {arg}").trim_end().to_string(),
        "test" => format!("{python} -m unittest {arg}").trim_end().to_string(),
        "add" | "remove" if packages.is_empty() => return Action::Usage(if cmd == "add" { "add PACKAGE   e.g. add requests" } else { "remove PACKAGE   e.g. remove requests" }),
        "add" | "remove" if odd => return say("That doesn't look like a package name. Use it like this: add requests"),
        "add" => {
            let names = packages.iter().map(|name| quoted(name)).collect::<Vec<_>>();
            // Then note it in requirements.txt, unless it's in there already.
            if !WINDOWS {
                return Action::Shell(format!(
                    "{make_own} install --disable-pip-version-check {0} && for p in {0}; do grep -qxF -- \"$p\" requirements.txt 2>/dev/null || echo \"$p\" >> requirements.txt; done",
                    names.join(" ")
                ));
            }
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
            if !WINDOWS {
                return Action::Shell(format!(
                    "{own} -m pip uninstall -y {names} && if [ -f requirements.txt ]; then grep -viE '^({any})[[:space:]]*([=<>~!;[]|$)' requirements.txt > requirements.tmp; mv requirements.tmp requirements.txt; fi"
                ));
            }
            format!(
                r"& {own} -m pip uninstall -y {names}; if ($LASTEXITCODE) {{ exit 1 }}; if (Test-Path requirements.txt) {{ $left = @(Get-Content requirements.txt | Where-Object {{ $_ -notmatch '^({any})\s*([\[=<>~!;]|$)' }}); Set-Content requirements.txt $left }}"
            )
        }
        "install" if !folder.join("requirements.txt").exists() => return say("There's no requirements.txt here, so there's nothing to get."),
        "install" => format!("{make_own} install --disable-pip-version-check -r requirements.txt"),
        "packages" if !has_own => return say("This project has no packages yet. Add one with add PACKAGE."),
        "packages" => format!("{}{own} -m pip list --disable-pip-version-check", if WINDOWS { "& " } else { "" }),
        _ => format!("{python} -m pip {arg}"),
    })
}

/// Has the project pytest? (Its packages are in .venv\Lib, or in .venv/lib/python3.13 on Linux and macOS.)
fn has_pytest(folder: &Path) -> bool {
    let inside = std::fs::read_dir(folder.join(".venv/lib")).into_iter().flatten().flatten().map(|entry| entry.path());
    inside.chain([folder.join(".venv/Lib")]).any(|lib| lib.join("site-packages/pytest").exists())
}

/// A project's name becomes a folder's name.
pub(crate) fn good_name(name: &str) -> Result<(), String> {
    let good = name.starts_with(|c: char| c.is_ascii_alphanumeric()) && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if good { Ok(()) } else { Err("Use letters, numbers, - and _ in the name, e.g. new hello".into()) }
}

/// new NAME: a folder with a main.py. The .venv is made by the first `add`, as it takes a while.
pub(crate) fn new_project(name: &str) -> Result<(), String> {
    good_name(name)?;
    let folder = PathBuf::from(name);
    std::fs::create_dir(&folder).map_err(|e| if folder.exists() { format!("There's already a folder called {name}.") } else { e.to_string() })?;
    std::fs::write(folder.join("main.py"), "print(\"Hello, world!\")\n").map_err(|e| e.to_string())?;
    crate::languages::mark(&folder, crate::Mode::Python).map_err(|e| e.to_string())?;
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
        *FOUND.lock().unwrap() = Some(("python", "Python 3.13.0"));
        let parse = |line: &str, folder: &Path| parse(line, folder, &[]);
        let shell = |action: Action| if let Action::Shell(line) = action { line } else { panic!("{action:?}") };
        let py = folder("py", &["main.py", "game.py"]);
        let rs = folder("rs", &["Cargo.toml"]);
        // The same words run Python here, and cargo in rust mode.
        assert!(shell(parse("run 5", &py)).ends_with("'python' 'main.py' 5"));
        assert!(shell(parse("run game.py", &py)).ends_with("'game.py'"));
        assert_eq!(crate::commands::parse("run 5"), Action::Shell("cargo run 5".into()));
        for line in ["run", "check", "test", "add requests", "pip install requests", "pip list"] {
            assert!(!shell(parse(line, &py)).contains("cargo"), "{line}");
        }
        assert!(shell(parse("pip install requests", &py)).contains(&format!("{OWN} -m pip install")));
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
    fn tells_code_from_commands() {
        let names = ["x".to_string(), "math".into(), "run".into()];
        for code in [
            "print(\"hello world\")", "print (\"hello world\")", "print \"old\"", "x", "x + 1", "x = 5", "y=5", "x += 1", "a, b = 1, 2", "n: int = 5", "x[0]", "\"hi\".upper()", "5 + 5", "-5 + 2", "[1, 2]", "f\"{x}\"",
            "for i in range(3): print(i)", "import random", "from math import pi", "math.pi", "random.randint(1, 6)", "x.y = 1", "x in [1]", "del x", "def f(): return 1", "len([1])", "not x", "# note", "run(5)", "run = 5",
        ] {
            assert!(is_code(code, &names), "{code}");
        }
        for command in [
            "run", "run main.py", "run - 5", "test", "test -v", "check", "help", "git status", "git commit -m \"a = b\"", "dir", "dir *.py", "cd ..", "cd (x)", "ls -la", "python -m venv .venv", "pip list", "notepad.exe", "code main.py", "add x==1",
            "del old.txt", "type main.py", "list", ".\\x.ps1", "$env:PATH", "& calc", "C:\\x.exe", "color accent #ff0000", "echo hi", "main.py", "exit",
        ] {
            assert!(!is_code(command, &names), "{command}");
        }
        assert_eq!(parse("exit()", Path::new("."), &[]), crate::commands::parse("exit"));
        // And rust mode never sees any of it as Python.
        assert!(matches!(crate::commands::parse("print(5)"), Action::Shell(_)));
        assert!(crate::commands::list(crate::Mode::Rust).iter().all(|(name, _, _)| !crate::python_words::WORDS.iter().any(|(word, _, _)| word == name)));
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
