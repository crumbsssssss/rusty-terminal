//! JavaScript, Java, C# and C++ mode. Each one has its own commands and its own tools, and works only in its own
//! kind of project: a command never runs in another language's project, and `new` never makes a project inside one.
//! What gets built stays in the project, and packages too. Rust and Python have their own files (commands.rs, python.rs).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use crate::Mode;
use crate::commands::{Action, data_dir, home};
use crate::os::{MAC, WINDOWS, quoted};

pub(crate) struct Language {
    pub(crate) mode: Mode,
    pub(crate) name: &'static str,
    /// What you type to go to its mode. The first one is the one Velora shows.
    words: &'static [&'static str],
    /// How its code files end.
    ends: &'static [&'static str],
    /// Programs that belong to it.
    tools: &'static [&'static str],
    /// Folders that `share` leaves out: they can be made again.
    pub(crate) made: &'static [&'static str],
    pub(crate) commands: &'static [(&'static str, &'static str, &'static str)],
    pub(crate) help: &'static [&'static str],
    missing: &'static str,
    keywords: &'static [&'static str],
}

pub(crate) static ALL: [Language; 4] = [
    Language {
        mode: Mode::JavaScript,
        name: "JavaScript",
        words: &["javascript", "js"],
        ends: &[".js", ".mjs", ".cjs"],
        tools: &["node", "npm", "npx"],
        made: &["node_modules"],
        commands: &[
            ("new", "NAME", "Make a new JavaScript project"),
            ("run", "FILE", "Start your program (main.js if you don't name a file)"),
            ("check", "", "Look for typing mistakes without running"),
            ("test", "", "Run your tests"),
            ("add", "PACKAGE", "Add a package to this project only, e.g. add chalk"),
            ("remove", "PACKAGE", "Take a package out of this project"),
            ("install", "", "Get every package package.json lists"),
            ("packages", "", "Show this project's packages"),
            ("version", "", "Show your Node.js version"),
        ],
        help: &[
            "JavaScript projects:",
            "  new NAME          make a new project, e.g. new hello",
            "  run               start your program (main.js, or run FILE.js)",
            "  check  test       look for typing mistakes, or run your tests",
            "Packages (only for this project):",
            "  add PACKAGE       add one            remove PACKAGE   take one out",
            "  packages          show them          install          get the ones package.json lists",
            "JavaScript itself:",
            "  version           show your Node.js version",
            "  console.log(5)    type JavaScript and it runs (each line on its own)",
        ],
        missing: "Node.js isn't on this computer. Get it from https://nodejs.org/en/download and open Velora again.",
        keywords: &["let", "const", "var", "function", "class", "async", "await", "throw", "typeof", "return", "export"],
    },
    Language {
        mode: Mode::Java,
        name: "Java",
        words: &["java"],
        ends: &[".java"],
        tools: &["java", "javac", "jar", "jshell", "mvn", "gradle"],
        made: &["build"],
        commands: &[
            ("new", "NAME", "Make a new Java project"),
            ("run", "FILE", "Build your project and start it"),
            ("build", "", "Build your project"),
            ("check", "", "Look for mistakes without running"),
            ("version", "", "Show your Java version"),
        ],
        help: &[
            "Java projects:",
            "  new NAME          make a new project, e.g. new hello",
            "  run               build it and start it (run FILE.java when more files can start)",
            "  build  check      only build it, or only look for mistakes",
            "  Libraries: put their .jar files in a folder called lib",
            "Java itself:",
            "  version           show your Java version",
            "  System.out.println(5);   type Java and it runs (each line on its own)",
        ],
        missing: "Java isn't on this computer. Get the JDK from https://adoptium.net and open Velora again.",
        keywords: &["int", "double", "String", "boolean", "char", "long", "float", "var", "final", "class", "record", "enum", "interface", "public", "private", "static", "throw", "return"],
    },
    Language {
        mode: Mode::CSharp,
        name: "C#",
        words: &["c#", "csharp", "cs"],
        ends: &[".cs"],
        tools: &["dotnet", "csc", "nuget"],
        made: &["bin", "obj"],
        commands: &[
            ("new", "NAME", "Make a new C# project"),
            ("run", "", "Build your project and start it"),
            ("build", "", "Build your project"),
            ("check", "", "Look for mistakes without running"),
            ("test", "", "Run your tests"),
            ("add", "PACKAGE", "Add a package to this project only, e.g. add Spectre.Console"),
            ("remove", "PACKAGE", "Take a package out of this project"),
            ("packages", "", "Show this project's packages"),
            ("version", "", "Show your .NET version"),
        ],
        help: &[
            "C# projects:",
            "  new NAME          make a new project, e.g. new hello",
            "  run               build your project and start it",
            "  build  check      only build it, or only look for mistakes",
            "  test              run your tests",
            "Packages (only for this project):",
            "  add PACKAGE       add one            remove PACKAGE   take one out",
            "  packages          show them",
            "C# itself:",
            "  version           show your .NET version",
            "  Console.WriteLine(5);   type C# and it runs (each line on its own)",
        ],
        missing: "C# isn't on this computer. Get the .NET SDK from https://dotnet.microsoft.com/download and open Velora again.",
        keywords: &["int", "double", "string", "bool", "char", "long", "float", "decimal", "var", "const", "using", "class", "record", "enum", "struct", "interface", "public", "private", "static", "throw", "return", "namespace"],
    },
    Language {
        mode: Mode::Cpp,
        name: "C++",
        words: &["c++", "cpp"],
        ends: &[".cpp", ".cc", ".cxx", ".hpp", ".h"],
        tools: &["cl", "g++", "gcc", "clang++", "clang", "cmake", "make"],
        made: &["build"],
        commands: &[
            ("new", "NAME", "Make a new C++ project"),
            ("run", "FILE", "Build your project and start it"),
            ("build", "", "Build your project"),
            ("check", "", "Look for mistakes without running"),
            ("version", "", "Show your C++ compiler's version"),
        ],
        help: &[
            "C++ projects:",
            "  new NAME          make a new project, e.g. new hello",
            "  run               build it and start it (run FILE.cpp when more files have a main)",
            "  build  check      only build it, or only look for mistakes",
            "C++ itself:",
            "  version           show your compiler's version",
            "  cout << 5;        type C++ and it runs (each line on its own)",
        ],
        missing: if WINDOWS {
            "A C++ compiler isn't on this computer. Get the Build Tools from https://visualstudio.microsoft.com/visual-cpp-build-tools/ and tick \"Desktop development with C++\"."
        } else if MAC {
            "A C++ compiler isn't on this computer. Type xcode-select --install to get it, then open Velora again."
        } else {
            "A C++ compiler isn't on this computer. Install the package g++ (on Fedora gcc-c++), then open Velora again."
        },
        keywords: &["int", "double", "string", "bool", "char", "long", "float", "auto", "const", "using", "class", "struct", "enum", "template", "unsigned", "void", "return", "throw", "namespace", "vector"],
    },
];

/// The language of a mode, if it's one of these four.
pub(crate) fn of(mode: Mode) -> Option<&'static Language> {
    ALL.iter().find(|language| language.mode == mode)
}

/// "js" is JavaScript mode, and so is "javascriptmode".
pub(crate) fn mode_named(word: &str) -> Option<Mode> {
    let word = word.to_lowercase();
    let word = word.strip_suffix("mode").unwrap_or(&word);
    ALL.iter().find(|language| language.words.contains(&word)).map(|language| language.mode)
}

/// Its name, and the word that goes to its mode.
fn called(mode: Mode) -> (&'static str, &'static str) {
    match of(mode) {
        Some(language) => (language.name, language.words[0]),
        None if mode == Mode::Python => ("Python", "python"),
        None => ("Rust", "rust"),
    }
}

impl Language {
    /// What runs it, and its version: ("node", "Node.js 26.13.1"). Looked up once.
    fn find(&self) -> Option<&'static (String, String)> {
        static FOUND: [OnceLock<Option<(String, String)>>; 4] = [const { OnceLock::new() }; 4];
        let i = ALL.iter().position(|language| language.mode == self.mode)?;
        FOUND[i].get_or_init(|| self.look()).as_ref()
    }

    fn look(&self) -> Option<(String, String)> {
        let version = |program: &str| {
            let out = Command::new(program).arg("--version").env("DOTNET_CLI_TELEMETRY_OPTOUT", "1").env("DOTNET_NOLOGO", "1").stdin(Stdio::null()).output().ok().filter(|out| out.status.success())?;
            let text = String::from_utf8_lossy(&out.stdout).to_string();
            let number = |word: &&str| word.trim_start_matches('v').starts_with(|c: char| c.is_ascii_digit());
            text.lines().next()?.split_whitespace().find(number).map(|word| word.trim_start_matches('v').to_string())
        };
        let named = |program: &str, name: &str| version(program).map(|number| (program.to_string(), format!("{name} {number}")));
        match self.mode {
            Mode::JavaScript => named("node", "Node.js"),
            Mode::Java => version("javac").map(|number| ("java".into(), format!("Java {number}"))), // the JDK: java alone can't build
            Mode::CSharp => named("dotnet", "C# with .NET"),
            _ => match microsoft() {
                Some(tools) => Some((tools.cl.display().to_string(), format!("C++ with MSVC {}", tools.version))),
                None => ["g++", "clang++", "c++"].iter().find_map(|name| named(name, &format!("C++ with {name}"))),
            },
        }
    }

    pub(crate) fn version(&self) -> Option<&'static str> {
        self.find().map(|(_, version)| version.as_str())
    }

    /// Why this mode can't run anything yet.
    pub(crate) fn missing(&self) -> Option<&'static str> {
        self.find().is_none().then_some(self.missing)
    }

    /// Velora's own folder for the lines you type in this mode, away from your files and the other languages.
    pub(crate) fn own_folder(&self) -> PathBuf {
        data_dir().join("code").join(self.words[self.words.len() - 1])
    }

    fn is_code_file(&self, name: &str) -> bool {
        self.ends.iter().any(|end| name.ends_with(end))
    }
}

/// Microsoft's C++ compiler. It needs to be told where its own files are; only the command that uses it gets that.
struct Microsoft {
    cl: PathBuf,
    version: String,
    include: String,
    lib: String,
}

fn microsoft() -> Option<Microsoft> {
    if !WINDOWS {
        return None;
    }
    let inside = |folder: &Path| {
        let mut found: Vec<PathBuf> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()).collect();
        found.sort();
        found.reverse(); // the newest first
        found
    };
    let programs: Vec<PathBuf> = ["ProgramFiles", "ProgramFiles(x86)"].iter().filter_map(|name| std::env::var_os(name)).map(PathBuf::from).collect();
    let studios = programs.iter().flat_map(|folder| inside(&folder.join("Microsoft Visual Studio"))).flat_map(|year| inside(&year));
    let tools = studios.flat_map(|studio| inside(&studio.join(r"VC\Tools\MSVC"))).find(|tools| tools.join(r"bin\Hostx64\x64\cl.exe").exists())?;
    let kits = programs.iter().map(|folder| folder.join(r"Windows Kits\10"));
    let (kit, number) = kits.flat_map(|kit| inside(&kit.join("Include")).into_iter().map(move |include| (kit.clone(), include))).find_map(|(kit, include)| {
        let number = include.file_name()?.to_string_lossy().to_string();
        (include.join("ucrt").exists() && kit.join("Lib").join(&number).join(r"ucrt\x64").exists()).then_some((kit, number))
    })?;
    let (include, lib) = (kit.join("Include").join(&number), kit.join("Lib").join(&number));
    let list = |folders: &[PathBuf]| folders.iter().map(|folder| folder.display().to_string()).collect::<Vec<_>>().join(";");
    Some(Microsoft {
        cl: tools.join(r"bin\Hostx64\x64\cl.exe"),
        version: tools.file_name()?.to_string_lossy().to_string(),
        include: list(&[tools.join("include"), include.join("ucrt"), include.join("um"), include.join("shared"), include.join("winrt")]),
        lib: list(&[tools.join(r"lib\x64"), lib.join(r"ucrt\x64"), lib.join(r"um\x64")]),
    })
}

/// Says whose project a folder is, for languages without a project file of their own (Java and C++, and Python's main.py).
const MARK: &str = ".velora";

pub(crate) fn mark(folder: &Path, mode: Mode) -> std::io::Result<()> {
    std::fs::write(folder.join(MARK), format!("{}\n", called(mode).0))
}

fn names_in(folder: &Path) -> Vec<String> {
    std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.file_name().to_string_lossy().to_string()).collect()
}

/// The languages whose project files are right in this folder.
fn marked(folder: &Path) -> Vec<Mode> {
    let names = names_in(folder);
    let has = |files: &[&str]| files.iter().any(|file| names.iter().any(|name| name == file));
    let mut found = Vec::new();
    let mut add = |yes: bool, mode: Mode| if yes && !found.contains(&mode) { found.push(mode) };
    if has(&[MARK]) {
        let text = std::fs::read_to_string(folder.join(MARK)).unwrap_or_default();
        [Mode::Python, Mode::Java, Mode::Cpp].into_iter().for_each(|mode| add(text.trim() == called(mode).0, mode));
    }
    add(has(&["Cargo.toml"]), Mode::Rust);
    add(has(&["requirements.txt", "pyproject.toml", ".venv"]), Mode::Python);
    add(has(&["package.json"]), Mode::JavaScript);
    add(names.iter().any(|name| [".csproj", ".sln", ".slnx"].iter().any(|end| name.ends_with(end))), Mode::CSharp);
    add(has(&["pom.xml", "build.gradle", "build.gradle.kts"]), Mode::Java);
    add(has(&["CMakeLists.txt"]), Mode::Cpp);
    found
}

/// The project this folder is in, and its language: the nearest folder with a project file. Your home folder and the
/// ones above it only count when you're right in them, as a lost file there would claim everything.
pub(crate) fn project(folder: &Path) -> Option<(PathBuf, Vec<Mode>)> {
    let home = home();
    folder.ancestors().filter(|dir| *dir == folder || !home.starts_with(dir)).find_map(|dir| Some((dir.to_path_buf(), marked(dir))).filter(|(_, modes)| !modes.is_empty()))
}

/// Why this command can't run here in `mode`: the folder belongs to another language.
pub(crate) fn in_the_way(mode: Mode, word: &str, folder: &Path) -> Option<String> {
    let works_on_project = ["new", "run", "build", "release", "check", "test", "bench", "fmt", "clippy", "clean", "doc", "add", "remove", "tree", "install", "packages"];
    if !works_on_project.contains(&word) || (mode == Mode::Rust && word == "install") {
        return None;
    }
    let (_, modes) = project(folder)?;
    let mine = match mode {
        Mode::Rust => folder.ancestors().any(|dir| dir.join("Cargo.toml").exists()), // where cargo looks
        Mode::Python => modes.contains(&mode) || crate::python::is_project(folder),
        _ => modes.contains(&mode),
    };
    let (name, go) = called(modes[0]);
    Some(if word == "new" {
        format!("You're inside a {name} project. Go out of it first (cd ..), so the two don't mix.")
    } else {
        format!("This is a {name} project. Type {go} to go to {go} mode, then try again.")
    })
    .filter(|_| !mine)
}

/// The language a program belongs to: cargo is Rust's, npm is JavaScript's.
fn owner_of(tool: &str) -> Option<Mode> {
    let mine = ALL.iter().find(|language| language.tools.contains(&tool)).map(|language| language.mode);
    mine.or(["python", "python3", "py", "pip"].contains(&tool).then_some(Mode::Python)).or(["cargo", "rustc", "rustup", "rustdoc", "rustfmt"].contains(&tool).then_some(Mode::Rust))
}

/// Is this line code, and not a command?
pub(crate) fn is_code(language: &Language, line: &str) -> bool {
    let line = line.trim();
    if line.starts_with(|c: char| c.is_ascii_digit() || "\"'`{[@".contains(c)) || ["//", "/*", "#include", "#define", "#pragma"].iter().any(|start| line.starts_with(start)) {
        return true;
    }
    let word = &line[..line.find(|c: char| !(c.is_alphanumeric() || "_.:".contains(c))).unwrap_or(line.len())];
    let after = &line[word.len()..];
    let rest = after.trim_start();
    if word.is_empty() || word.starts_with('.') || after.starts_with(['-', '\\', '/']) {
        return false;
    }
    let has = |signs: &str| line.contains(|c| signs.contains(c));
    let command = crate::commands::list(language.mode).iter().any(|(name, _, _)| name.split(' ').next() == Some(word)) || crate::community::shell_word(word);
    after.starts_with('(')
        || (rest.starts_with('(') && (word.contains('.') || word.contains("::") || ["if", "for", "while", "switch", "catch"].contains(&word)))
        || (word == "new" && after.contains('('))
        || (word == "import" && has("'\";*{"))
        || (word == "import" && language.mode == Mode::Java)
        || (["try", "do", "else"].contains(&word) && rest.starts_with('{'))
        || (language.keywords.contains(&word) && after.starts_with([' ', '<', '[']) && has("=;({"))
        || (!command && (line.ends_with([';', '{']) || rest.starts_with("= ") || rest.starts_with("+=") || rest.starts_with("<<") || rest.starts_with("++")))
}

/// Turns a line typed in one of these modes into an Action.
pub(crate) fn parse(language: &'static Language, input: &str, folder: &Path) -> Action {
    let input = input.trim_end().trim_start_matches(['\n', '\r']);
    if input.lines().find(|line| !line.trim().is_empty()).is_some_and(|line| is_code(language, line)) {
        return language.missing().map_or_else(|| Action::Code(language.mode, input.to_string()), |why| Action::Say(why.into()));
    }
    let input = &input.split('\n').map(str::trim).collect::<Vec<_>>().join(" ");
    let input = input.trim();
    let (word, arg) = input.split_once(' ').map_or((input, ""), |(word, arg)| (word, arg.trim()));
    let cmd = word.strip_prefix('/').unwrap_or(word);
    if arg.is_empty() && let Some(mode) = mode_named(cmd) {
        return Action::Go(mode);
    }
    if !language.commands.iter().any(|(name, _, _)| *name == cmd) {
        if arg.is_empty() && cmd == "python" {
            return Action::Python;
        }
        if let Some(owner) = owner_of(cmd) {
            let (name, go) = called(owner);
            // Its own programs run as you typed them.
            return if owner == language.mode { Action::Shell(input.into()) } else { Action::Say(format!("{cmd} is for {name}. Type {go} to go to {go} mode.")) };
        }
        let others = ALL.iter().flat_map(|other| other.commands).chain(crate::python::COMMANDS.iter().filter(|(name, _, _)| *name != "rust"));
        if crate::commands::is_rust_only(cmd) || others.into_iter().any(|(name, _, _)| *name == cmd) {
            return Action::Say(format!("{} mode has no {cmd}. Type help to see what it has.", language.name));
        }
        return crate::commands::parse(input);
    }
    match cmd {
        "new" if arg.is_empty() => return Action::Usage("new NAME   e.g. new hello"),
        "new" => return in_the_way(language.mode, cmd, folder).map_or_else(|| Action::NewProject(language.mode, arg.to_string()), Action::Say),
        _ => {}
    }
    if let Some(why) = in_the_way(language.mode, cmd, folder).or_else(|| language.missing().map(str::to_string)) {
        return Action::Say(why);
    }
    language.command(cmd, arg, folder).unwrap_or_else(|other| other)
}

/// One command after the other, if the first one worked. The exit code is your program's own.
fn both(first: String, then: String) -> String {
    if WINDOWS { format!("{first}; if ($LASTEXITCODE) {{ exit $LASTEXITCODE }}; {}", ending(then)) } else { format!("{first} && {then}") }
}

fn ending(line: String) -> String {
    if WINDOWS { format!("{line}; exit $LASTEXITCODE") } else { line }
}

/// Settings for this one command. No other command sees them.
fn with(settings: &[(&str, &str)]) -> String {
    settings.iter().map(|(name, value)| if WINDOWS { format!("$env:{name}={}; ", quoted(value)) } else { format!("export {name}={}; ", quoted(value)) }).collect()
}

/// Runs a program: PowerShell needs the & in front of a name in quotes.
fn start(program: &str, words: &[String]) -> String {
    let words: Vec<String> = std::iter::once(program.to_string()).chain(words.iter().cloned()).map(|word| quoted(&word)).collect();
    format!("{}{}", if WINDOWS { "& " } else { "" }, words.join(" "))
}

fn words(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| word.to_string()).collect()
}

const FINE: &str = "No mistakes found.";
/// Nothing of .NET stays running afterwards, and nothing is sent to Microsoft.
const DOTNET: [(&str, &str); 5] = [("DOTNET_CLI_TELEMETRY_OPTOUT", "1"), ("DOTNET_NOLOGO", "1"), ("MSBUILDDISABLENODEREUSE", "1"), ("UseSharedCompilation", "false"), ("DOTNET_CLI_UI_LANGUAGE", "en")];
/// Java code you typed starts on this file's second line (tidy counts from the first).
const JAVA_CODE: &str = "code.java";
/// So é and emoji come out right.
const JAVA_TEXT: [&str; 3] = ["-Dstdout.encoding=UTF-8", "-Dstderr.encoding=UTF-8", "-Dstdin.encoding=UTF-8"];

impl Language {
    /// run, build, add and so on, as a line for the shell. (Err is what to show instead.)
    fn command(&self, cmd: &str, arg: &str, folder: &Path) -> Result<Action, Action> {
        let say = |text: String| Action::Say(text);
        let node = |tool: &str, args: &[String]| ending(start(&if WINDOWS { format!("{tool}.cmd") } else { tool.to_string() }, args)); // npm.ps1 is often not allowed to run
        let dotnet = |args: &[&str], rest: &str| ending(format!("{}{} {rest}", with(&DOTNET), start("dotnet", &words(args))));
        if cmd == "version" {
            return Ok(match self.mode {
                Mode::JavaScript => Action::Shell(format!("{}; {}", start("node", &words(&["--version"])), node("npm", &words(&["--version"])))),
                Mode::Java => Action::Shell(ending(start("java", &words(&["--version"])))),
                _ => say(self.version().unwrap_or_default().to_string()),
            });
        }
        let root = project(folder).filter(|(_, modes)| modes.contains(&self.mode)).map(|(root, _)| root);
        if let Some(root) = root.as_ref().filter(|root| *root != folder) {
            return Err(say(format!("Go to your project's main folder first: cd {}", root.display())));
        }
        let mut files = Vec::new();
        // A folder without a project file can be full of other things: only the files right in it count.
        self.code_files(folder, "", root.is_some(), &mut files);
        if root.is_none() && files.is_empty() {
            return Err(say(format!("There's no {} project here. Make one with new NAME, or go into one with cd NAME.", self.name)));
        }
        if self.mode == Mode::Java && ["pom.xml", "build.gradle", "build.gradle.kts"].iter().any(|name| folder.join(name).exists()) {
            return Err(say("This project has its own build tool. Use that one: mvn package (for pom.xml) or gradle run (for build.gradle).".into()));
        }
        if self.mode == Mode::CSharp && root.is_none() {
            return Err(say("C# needs a project. Make one with new NAME, go into it with cd NAME, and put your code in Program.cs.".into()));
        }
        let packages: Vec<String> = arg.split_whitespace().map(str::to_string).collect();
        if ["add", "remove"].contains(&cmd) {
            let good = |name: &String| name.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '@') && name.chars().all(|c| c.is_ascii_alphanumeric() || "@/._-^~".contains(c));
            match (&packages[..], self.mode) {
                ([], _) => return Err(Action::Usage(if cmd == "add" { "add PACKAGE" } else { "remove PACKAGE" })),
                _ if !packages.iter().all(good) => return Err(say("That doesn't look like a package name.".into())),
                (_, Mode::JavaScript) if root.is_none() => return Err(say("Packages need a project. Make one with new NAME, then go into it with cd NAME.".into())),
                ([_, _, ..], Mode::CSharp) => return Err(say("One package at a time, please.".into())),
                _ => {}
            }
        }
        // The file to start: the one you named, or else the one that can start.
        let (named, rest) = match arg.split_once(' ').unwrap_or((arg, "")) {
            (first, rest) if self.is_code_file(first) => (Some(first.replace('\\', "/")), rest),
            _ => (None, arg),
        };
        if let Some(name) = named.as_ref().filter(|name| !files.contains(name)) {
            return Err(say(format!("There's no {name} here.")));
        }
        let out = if root.is_some() { "build".to_string() } else { self.own_folder().join("out").display().to_string().replace('\\', "/") };
        let text = |name: &String| std::fs::read_to_string(folder.join(name)).unwrap_or_default();
        let line = match (self.mode, cmd) {
            (Mode::JavaScript, "run") => {
                let usual = ["main.js", "index.js", "app.js", "main.mjs", "index.mjs"].iter().find(|name| files.iter().any(|file| file == *name)).map(|name| name.to_string());
                let file = named.or(usual).or_else(|| files.first().filter(|_| files.len() == 1).cloned());
                let Some(file) = file else { return Err(say("There's no main.js here. Say which file: run FILE.js".into())) };
                ending(format!("{} {rest}", start("node", &[self.node_settings(), vec![file]].concat())))
            }
            (Mode::JavaScript, "check") => {
                let list = files.iter().map(|name| quoted(name)).collect::<Vec<_>>();
                if WINDOWS {
                    format!("$bad = 0; foreach ($f in {}) {{ & 'node' --check $f; if ($LASTEXITCODE) {{ $bad = 1 }} }}; if (!$bad) {{ '{FINE}' }}; exit $bad", if list.is_empty() { "@()".into() } else { list.join(",") })
                } else {
                    format!("bad=0; for f in {}; do node --check \"$f\" || bad=1; done; [ $bad = 0 ] && echo '{FINE}'; exit $bad", list.join(" "))
                }
            }
            (Mode::JavaScript, "test") => ending(format!("{} {arg}", start("node", &words(&["--test"])))),
            (Mode::JavaScript, "add") => node("npm", &[words(&["install", "--no-fund", "--no-audit"]), packages].concat()),
            (Mode::JavaScript, "remove") => node("npm", &[words(&["uninstall", "--no-fund", "--no-audit"]), packages].concat()),
            (Mode::JavaScript, "install") if root.is_none() => return Err(say("There's no package.json here, so there's nothing to get.".into())),
            (Mode::JavaScript, "install") => node("npm", &words(&["install", "--no-fund", "--no-audit"])),
            (Mode::JavaScript, _) => node("npm", &words(&["ls"])),

            (Mode::CSharp, "run") => dotnet(&["run", "--"], arg),
            (Mode::CSharp, "test") => dotnet(&["test"], arg),
            (Mode::CSharp, "add") => both(format!("{}{}", with(&DOTNET), start("dotnet", &words(&["add", "package", &packages[0]]))), done(&format!("Added {}.", packages[0]))),
            (Mode::CSharp, "remove") => both(format!("{}{}", with(&DOTNET), start("dotnet", &words(&["remove", "package", &packages[0]]))), done(&format!("Removed {}.", packages[0]))),
            (Mode::CSharp, "packages") => dotnet(&["list", "package"], ""),
            // Quiet: only what is wrong, not where it put every file.
            (Mode::CSharp, _) => both(format!("{}{}", with(&DOTNET), start("dotnet", &words(&["build", "-v:q", "-clp:NoSummary"]))), done(if cmd == "check" { FINE } else { "Built. Type run to start it." })),

            (_, "run") => {
                let can_start: Vec<&String> = files.iter().filter(|name| has_main(&text(name))).collect();
                let usual = |name: &&&String| ["main.cpp", "src/main.cpp", "Main.java", "src/Main.java"].contains(&name.as_str());
                let main = named.as_ref().or_else(|| can_start.iter().find(usual).copied()).or_else(|| can_start.first().filter(|_| can_start.len() == 1).copied());
                let Some(main) = main else {
                    return Err(say(if can_start.is_empty() { "No file here has a main, so there's nothing to start.".into() } else { format!("More files here can start. Say which one: run {}", can_start[0]) }));
                };
                if self.mode == Mode::Java {
                    both(self.compile(&files, &out), java(&out, &class_name(main, &text(main)), rest))
                } else {
                    // Other files with a main are other programs.
                    let used: Vec<String> = files.iter().filter(|name| *name == main || !can_start.contains(name)).cloned().collect();
                    both(self.compile(&used, &out), format!("{} {rest}", start(&program_in(&out), &[])))
                }
            }
            (Mode::Cpp, "build") => {
                let mains = files.iter().filter(|name| has_main(&text(name))).count();
                if mains != 1 {
                    return Err(say(if mains == 0 { "No file here has a main, so there's nothing to build. check looks for mistakes.".into() } else { "More files here have a main. Build and start one with run FILE.cpp".into() }));
                }
                both(self.compile(&files, &out), done(&format!("Built {}", program_in(&out))))
            }
            (Mode::Cpp, _) => both(self.compiler(&words(if microsoft_used() { &["/Zs"] } else { &["-fsyntax-only"] }), &files), done(FINE)),
            (_, "build") => both(self.compile(&files, &out), done("Built. Type run to start it.")),
            _ => both(self.compile(&files, &self.own_folder().join("check").display().to_string().replace('\\', "/")), done(FINE)),
        };
        Ok(Action::Shell(self.own_text(line.trim_end())))
    }

    /// This language's code files in `folder`, as paths from there. Not the built ones, the packages, or a project inside it.
    fn code_files(&self, folder: &Path, start: &str, deeper: bool, found: &mut Vec<String>) {
        let mut entries: Vec<_> = std::fs::read_dir(folder).into_iter().flatten().flatten().collect();
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let name = entry.file_name().to_string_lossy().to_string();
            let Ok(kind) = entry.file_type() else { continue }; // a link is neither, so it never leads out of the project
            if kind.is_file() && self.is_code_file(&name) {
                found.push(format!("{start}{name}"));
            } else if deeper && kind.is_dir() && !name.starts_with('.') && !["build", "node_modules", "target", "bin", "obj", "lib"].contains(&name.as_str()) && marked(&entry.path()).is_empty() {
                self.code_files(&entry.path(), &format!("{start}{name}/"), true, found);
            }
        }
    }

    /// Builds Java or C++ files into `out`.
    fn compile(&self, files: &[String], out: &str) -> String {
        if self.mode == Mode::Java {
            return start("javac", &[words(&["-J-Dstderr.encoding=UTF-8", "-encoding", "UTF-8", "-cp", "lib/*", "-d", out]), files.to_vec()].concat());
        }
        let make = if WINDOWS { format!("[void](New-Item -ItemType Directory -Force {}); ", quoted(out)) } else { format!("mkdir -p {} && ", quoted(out)) };
        // shortcut: two files with the same name in different folders would share one .obj; give each its own when someone needs it.
        let to = if microsoft_used() { vec![format!("/Fo:{out}/"), format!("/Fe:{}", program_in(out))] } else { words(&["-o", &program_in(out)]) };
        format!("{make}{}", self.compiler(&to, files))
    }

    /// The C++ compiler with these settings.
    fn compiler(&self, settings: &[String], files: &[String]) -> String {
        let files: Vec<String> = files.iter().filter(|name| !name.ends_with(".h") && !name.ends_with(".hpp")).cloned().collect();
        let Some(tools) = microsoft().filter(|_| microsoft_used()) else {
            let program = self.find().map_or("g++", |(program, _)| program);
            return start(program, &[words(&["-std=c++20", "-Wall", "-Wextra", "-I.", "-Iinclude"]), settings.to_vec(), files].concat());
        };
        // It says each file's name first, which isn't news.
        let quiet = r" | Where-Object { $_ -notmatch '^\S+\.(cpp|cc|cxx)$|^(Generating Code|Compiling)\.\.\.$' }";
        let line = start(&tools.cl.display().to_string(), &[words(&["/nologo", "/utf-8", "/std:c++20", "/EHsc", "/W3", "/I.", "/Iinclude"]), settings.to_vec(), files].concat());
        format!("{}{line}{quiet}", with(&[("INCLUDE", &tools.include), ("LIB", &tools.lib), ("VSLANG", "1033")]))
    }

    /// Code you typed, as a small program of its own in Velora's folder. It starts in the folder you're in.
    pub(crate) fn typed(&self, code: &str) -> std::io::Result<String> {
        let folder = self.own_folder();
        let (file, text) = self.program_of(code);
        std::fs::create_dir_all(&folder)?;
        std::fs::write(folder.join(file), text)?;
        let path = |name: &str| folder.join(name).display().to_string().replace('\\', "/");
        let out = path("out");
        let line = match self.mode {
            Mode::JavaScript => ending(start("node", &[self.node_settings(), vec![path(file)]].concat())),
            Mode::Java => ending(start("java", &[words(&JAVA_TEXT), vec![path(file)]].concat())), // java builds one file itself
            Mode::CSharp => {
                std::fs::write(folder.join("code.csproj"), self.csproj())?;
                ending(format!("{}{}", with(&DOTNET), start("dotnet", &words(&["run", "--project", &path("code.csproj")]))))
            }
            _ => both(self.compile(&[path(file)], &out), start(&program_in(&out), &[])),
        };
        Ok(self.own_text(&line))
    }

    /// Windows: a C# program reads é in the console's old letters. It has a console of its own (see runner.rs), so
    /// this changes nothing for Velora or your other programs.
    fn own_text(&self, line: &str) -> String {
        if WINDOWS && self.mode == Mode::CSharp {
            return format!("$utf8 = New-Object Text.UTF8Encoding $false; [Console]::InputEncoding = $utf8; [Console]::OutputEncoding = $utf8; {line}");
        }
        line.to_string()
    }

    /// The file for code you typed. (Not main.cpp or so: an error would seem to be about your own file.) A whole program stays as it is; loose lines get a main around them. The line
    /// numbers stay yours, so an error names the right line.
    fn program_of(&self, code: &str) -> (&'static str, String) {
        let first = |c: char| c.is_ascii_digit() || c == '"';
        let value = !code.contains([';', '\n']) && code.starts_with(first); // 5 + 5: show what it is
        match self.mode {
            Mode::JavaScript if ["import ", "await ", "export "].iter().any(|word| code.lines().any(|line| line.starts_with(word))) => ("main.mjs", code.to_string()),
            Mode::JavaScript => (
                "main.js",
                format!(
                    "globalThis.require = require('node:module').createRequire(process.cwd() + '/code.js'); const value = require('node:vm').runInThisContext({}, {{ filename: 'code.js' }}); if (value !== undefined) console.log(value);\n",
                    serde_json::json!(code)
                ),
            ),
            _ if has_main(code) || (self.mode == Mode::CSharp && !value) => (["Program.java", "code.cs", "code.cpp"][if self.mode == Mode::Java { 0 } else if self.mode == Mode::CSharp { 1 } else { 2 }], code.to_string()),
            Mode::CSharp => ("code.cs", format!("Console.WriteLine({code});\n")),
            _ => {
                // import and #include have to stay above main; an empty line takes their place.
                let above = |line: &&str| ["import ", "#", "using namespace "].iter().any(|start| line.trim_start().starts_with(start));
                let top: Vec<&str> = code.lines().filter(above).collect();
                let mut body = code.lines().map(|line| if above(&line) { "" } else { line }).collect::<Vec<_>>().join("\n");
                if !body.trim_end().ends_with([';', '}']) && !body.trim().is_empty() && !value {
                    body.push(';');
                }
                if self.mode == Mode::Java {
                    let body = if value { format!("System.out.println({body});") } else { body };
                    let usual = "import java.util.*; import java.util.function.*; import java.util.stream.*; import java.io.*; import java.math.*; import java.time.*;";
                    return (JAVA_CODE, format!("{usual} {} public class code {{ public static void main(String[] args) throws Exception {{\n{body}\n}} }}\n", top.join(" ")));
                }
                let body = if value { format!("cout << ({body});") } else { body };
                let usual = ["iostream", "string", "vector", "map", "set", "algorithm", "cmath", "memory", "functional"].map(|name| format!("#include <{name}>\n")).concat();
                ("code.cpp", format!("{usual}{}\nusing namespace std;\nint main() {{\n#line 1\n{body}\n}}\n", top.join("\n")))
            }
        }
    }

    /// Node.js never ends a program that asked you something, as Velora stays ready to send more. This lets it.
    fn node_settings(&self) -> Vec<String> {
        let number = self.version().and_then(|version| version.rsplit(' ').next()?.split('.').next()?.parse().ok()).unwrap_or(0);
        if number < 20 {
            return Vec::new(); // it doesn't know --import yet
        }
        words(&["--import", "data:text/javascript,process.stdin.on(`pause`,()=>process.stdin.unref?.()).on(`resume`,()=>process.stdin.ref?.())"])
    }

    fn csproj(&self) -> String {
        let number = self.version().and_then(|version| version.rsplit(' ').next()).and_then(|number| number.split('.').next()).unwrap_or("10");
        format!("<Project Sdk=\"Microsoft.NET.Sdk\">\n\n  <PropertyGroup>\n    <OutputType>Exe</OutputType>\n    <TargetFramework>net{number}.0</TargetFramework>\n    <ImplicitUsings>enable</ImplicitUsings>\n    <Nullable>enable</Nullable>\n  </PropertyGroup>\n\n</Project>\n")
    }

    /// new NAME: a folder with a first program. Gives the file your code is in.
    pub(crate) fn new_project(&self, inside: &Path, name: &str) -> Result<&'static str, String> {
        crate::python::good_name(name)?;
        let folder = inside.join(name);
        std::fs::create_dir(&folder).map_err(|e| if folder.exists() { format!("There's already a folder called {name}.") } else { e.to_string() })?;
        let write = |file: &str, text: &str| std::fs::write(folder.join(file), text).map_err(|e| e.to_string());
        let (file, text) = match self.mode {
            Mode::JavaScript => ("main.js", "console.log(\"Hello, world!\");\n"),
            Mode::Java => ("Main.java", "public class Main {\n    public static void main(String[] args) {\n        System.out.println(\"Hello, world!\");\n    }\n}\n"),
            Mode::CSharp => ("Program.cs", "Console.WriteLine(\"Hello, world!\");\n"),
            _ => ("main.cpp", "#include <iostream>\n\nint main() {\n    std::cout << \"Hello, world!\\n\";\n}\n"),
        };
        write(file, text)?;
        write(".gitignore", &self.made.iter().map(|name| format!("{name}/\n")).collect::<String>())?;
        match self.mode {
            Mode::JavaScript => write("package.json", &format!("{{\n  \"name\": \"{}\",\n  \"version\": \"1.0.0\",\n  \"private\": true,\n  \"main\": \"main.js\"\n}}\n", name.to_lowercase()))?,
            Mode::CSharp => write(&format!("{name}.csproj"), &self.csproj())?,
            _ => mark(&folder, self.mode).map_err(|e| e.to_string())?,
        }
        Ok(file)
    }
}

/// The compiler we use is Microsoft's (and not g++).
fn microsoft_used() -> bool {
    of(Mode::Cpp).and_then(Language::find).is_some_and(|(program, _)| program.ends_with("cl.exe"))
}

fn program_in(out: &str) -> String {
    format!("{}{out}/main{}", if out.contains('/') { "" } else { "./" }, if WINDOWS { ".exe" } else { "" })
}

fn done(text: &str) -> String {
    format!("echo {}", quoted(text))
}

fn java(out: &str, class: &str, rest: &str) -> String {
    let classes = format!("{out}{}lib/*", if WINDOWS { ";" } else { ":" });
    format!("{} {rest}", start("java", &[words(&JAVA_TEXT), words(&["-cp", &classes, class])].concat()))
}

/// Has this code a main? (`void main(` in Java and C#, `int main(` in C++.)
fn has_main(code: &str) -> bool {
    code.lines().map(str::trim_start).any(|line| !line.starts_with("//") && ["void main(", "int main(", "void Main(", "int Main("].iter().any(|main| line.contains(main)))
}

/// The class in a Java file: Main, or its package and the class (game.Main).
fn class_name(file: &str, code: &str) -> String {
    let class = file.rsplit('/').next().unwrap_or(file).trim_end_matches(".java");
    let package = code.lines().find_map(|line| line.trim().strip_prefix("package ")).map(|name| name.trim_end_matches(';').trim());
    package.map_or(class.to_string(), |package| format!("{package}.{class}"))
}

/// What a line of output says about a mistake.
#[derive(Debug, PartialEq)]
pub(crate) enum Said {
    Error { code: String, place: Option<String> },
    Warning,
    /// What .NET says about its own work.
    Noise,
    /// Where the mistake is: said before the error (JavaScript) or after it (Java and C#).
    Place(String),
}

/// Reads one line of output in one of these modes: is it about a mistake?
pub(crate) fn said(mode: Mode, line: &str) -> Option<Said> {
    of(mode)?;
    let place = place_in(line).map(|(_, place)| place);
    let first = |text: &str| text.split([':', ' ']).next().unwrap_or("").to_string();
    if mode == Mode::JavaScript {
        let alone = place.clone().filter(|place| place.len() == line.trim().len());
        return alone.map(Said::Place).or_else(|| (!line.starts_with(' ')).then(|| crate::python::error_name(line.trim_start_matches("Uncaught ")))?.map(|name| Said::Error { code: name.into(), place: None }));
    }
    if mode == Mode::CSharp {
        let work = ["X.509", "Adding PackageReference", "Removing PackageReference", "  GET ", "  OK ", "  CACHE ", "Restoring packages", "Installed ", "Package '", "PackageReference for", "Generating MSBuild", "Writing assets", "Assets file"];
        let info = line.strip_prefix("info : ").is_some_and(|rest| work.iter().any(|start| rest.starts_with(start))) || line.starts_with("log  : Restored ");
        let build = ["Determining projects to restore...", "All projects are up-to-date for restore.", "Build FAILED.", "The build failed. Fix the build errors and run again."].contains(&line.trim());
        let count = line.trim().strip_suffix(" Warning(s)").or(line.trim().strip_suffix(" Error(s)")).is_some_and(|number| number.chars().all(|c| c.is_ascii_digit()));
        if info || build || count || line.starts_with("Time Elapsed 0") {
            return Some(Said::Noise);
        }
    }
    // main.cpp(2): error C2059: ..., Program.cs(1,8): error CS1002: ..., Main.java:3: error: ..., main.cpp:3:5: error: ...
    for sign in [": error", ": fatal error"] {
        if let Some((before, after)) = line.split_once(sign) && (place.is_some() || before.ends_with("LINK ") || before.ends_with(".obj ") || before == "g++") && after.starts_with([' ', ':']) {
            let code = first(after.trim_start_matches([' ', ':']));
            return Some(Said::Error { code: if code.ends_with(|c: char| c.is_ascii_digit()) { code } else { String::new() }, place });
        }
    }
    if place.is_some() && line.contains(": warning") {
        return Some(Said::Warning);
    }
    let thrown = line.strip_prefix("Exception in thread ").and_then(|rest| rest.split_once("\" ")).map(|(_, rest)| rest).or(line.strip_prefix("Unhandled exception. "));
    if let Some(thrown) = thrown {
        return Some(Said::Error { code: first(thrown).rsplit('.').next().unwrap_or("").to_string(), place: None });
    }
    // Only your own files: Java's have the module in front, and .NET's have no file at all.
    place.filter(|_| line.trim_start().starts_with("at ") && !line.split('(').next().unwrap_or("").contains('/')).map(Said::Place)
}

/// A file and line of these languages in a line: (what is on screen, what opens it), e.g. ("Program.cs(1,8)", "Program.cs:1:8").
pub(crate) fn place_in(text: &str) -> Option<(String, String)> {
    for end in ALL.iter().flat_map(|language| language.ends) {
        for (at, _) in text.match_indices(end) {
            let after = &text[at + end.len()..];
            let numbers = after.strip_prefix(":line ").or(after.strip_prefix(':')).or(after.strip_prefix('('))?;
            let length = numbers.find(|c: char| !(c.is_ascii_digit() || c == ':' || c == ',')).unwrap_or(numbers.len());
            let numbers = numbers[..length].trim_end_matches(':');
            if !numbers.starts_with(|c: char| c.is_ascii_digit()) {
                continue;
            }
            let start = text[..at].rfind(['(', ' ', '"', '\t']).map_or(0, |i| i + 1);
            let shown = at + end.len() + after.find(numbers).unwrap_or(0) + numbers.len();
            let shown = shown + usize::from(after.starts_with('(') && text[shown..].starts_with(')'));
            return Some((text[start..shown].to_string(), format!("{}:{}", text[start..at + end.len()].trim_start_matches("file:///"), numbers.replace(',', ":"))));
        }
    }
    None
}

/// Your own files without the long way to them, and without the project at the end (C# says that on every line).
pub(crate) fn tidy(mode: Mode, line: &str) -> String {
    let Some(language) = of(mode) else { return line.to_string() };
    let mut line = line.to_string();
    for folder in std::env::current_dir().into_iter().chain([language.own_folder()]) {
        let folder = folder.display().to_string();
        let slashes = folder.replace('\\', "/");
        for start in [format!("file:///{}/", slashes.trim_start_matches('/')), format!("{slashes}/"), format!("{folder}\\"), format!("{slashes}\\")] {
            line = line.replace(&start, "");
        }
    }
    if mode == Mode::Java && let Some((before, after)) = line.split_once(&format!("{JAVA_CODE}:")) {
        let length = after.find(|c: char| !c.is_ascii_digit()).unwrap_or(after.len());
        if let Ok(number) = after[..length].parse::<usize>() {
            line = format!("{before}{JAVA_CODE}:{}{}", number.saturating_sub(1).max(1), &after[length..]);
        }
    }
    match line.rfind(" [") {
        Some(at) if mode == Mode::CSharp && line.ends_with("proj]") => line[..at].to_string(),
        _ => line,
    }
}

/// Why a C++ program suddenly stopped: its exit code only says it in numbers.
pub(crate) fn crashed(mode: Mode, code: i32) -> Option<&'static str> {
    Some(match code {
        _ if mode != Mode::Cpp => return None,
        -1073741819 | 139 => "Your program crashed: it used memory that isn't its own (like a place past the end of an array, or an empty pointer).",
        -1073741676 | 136 => "Your program crashed: it divided by zero.",
        -1073741571 => "Your program crashed: a function kept calling itself until there was no room left.",
        -1073740791 | 134 => "Your program crashed: an error was thrown and nothing caught it.",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("velora-languages-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    /// Every language against every other one: nothing runs in, or is made in, a project of another language.
    #[test]
    fn languages_stay_apart() {
        let all = folder("apart");
        let modes = [Mode::Rust, Mode::Python, Mode::JavaScript, Mode::Java, Mode::CSharp, Mode::Cpp];
        for mode in modes {
            let project = all.join(called(mode).1.replace('+', "p").replace('#', "sharp"));
            match of(mode) {
                Some(language) => {
                    let name = project.file_name().unwrap().to_string_lossy().to_string();
                    let file = language.new_project(&all, &name).unwrap();
                    assert!(project.join(file).exists() && language.new_project(&all, &name).is_err());
                }
                None if mode == Mode::Python => {
                    std::fs::create_dir(&project).unwrap();
                    mark(&project, mode).unwrap();
                }
                None => {
                    std::fs::create_dir(&project).unwrap();
                    std::fs::write(project.join("Cargo.toml"), "").unwrap();
                }
            }
            let deeper = project.join("inside");
            std::fs::create_dir(&deeper).unwrap();
            for folder in [&project, &deeper] {
                assert_eq!(super::project(folder), Some((project.clone(), vec![mode])));
                for other in modes {
                    for word in ["new", "run", "check", "test", "add"] {
                        let why = in_the_way(other, word, folder);
                        assert_eq!(why.is_some(), other != mode, "{word} of {other:?} in {folder:?}: {why:?}");
                        if let Some(language) = of(other).filter(|_| other != mode) {
                            assert!(matches!(parse(language, &format!("{word} x"), folder), Action::Say(_)), "{word} of {other:?} in {folder:?}");
                        }
                    }
                }
            }
        }
        // A project inside another one keeps its files to itself.
        let (js, mut found) = (of(Mode::JavaScript).unwrap(), Vec::new());
        js.new_project(&all.join("cpp"), "web").ok();
        std::fs::create_dir_all(all.join("javascript/node_modules")).unwrap();
        std::fs::write(all.join("javascript/node_modules/other.js"), "").unwrap();
        js.code_files(&all, "", true, &mut found);
        assert!(found.is_empty(), "{found:?}");
        js.code_files(&all.join("javascript"), "", true, &mut found);
        assert_eq!(found, ["main.js"]);
        // Tools and commands of another language aren't here either, and no list has them.
        let cpp = of(Mode::Cpp).unwrap();
        for line in ["cargo run", "npm install x", "dotnet run", "python main.py", "java Main.java", "add x", "clippy"] {
            assert!(matches!(parse(cpp, line, &all), Action::Say(_)), "{line}");
        }
        assert!(crate::commands::list(Mode::Cpp).iter().all(|(name, _, _)| !name.starts_with("cargo") && *name != "add" && *name != "pip"));
        assert_eq!((parse(cpp, "rust", &all), parse(cpp, "js", &all), parse(cpp, "python", &all)), (Action::Rust, Action::Go(Mode::JavaScript), Action::Python));
        assert_eq!((crate::commands::parse("C#"), crate::commands::parse("java -version")), (Action::Go(Mode::CSharp), Action::Shell("java -version".into())));
        let _ = std::fs::remove_dir_all(&all);
    }

    #[test]
    fn tells_code_from_commands() {
        let code = [
            (Mode::JavaScript, vec!["console.log(\"hi\")", "console.log (5)", "let x = 5", "5 + 5", "for (let i = 0; i < 3; i++) console.log(i)", "import fs from 'fs'", "new Date()", "x = 5"]),
            (Mode::Java, vec!["System.out.println(5);", "int x = 5;", "import java.util.List;", "public class Main {", "List<String> x = List.of();"]),
            (Mode::CSharp, vec!["Console.WriteLine(\"hi\");", "var x = 5;", "using System;", "string name = Console.ReadLine();"]),
            (Mode::Cpp, vec!["#include <iostream>", "cout << 5;", "std::cout << \"hi\"", "int main() {", "vector<int> x = {1, 2};"]),
        ];
        for (mode, lines) in code {
            let language = of(mode).unwrap();
            lines.into_iter().for_each(|line| assert!(is_code(language, line), "{line}"));
            for line in ["run", "run 5", "new hello", "cd my folder", "git add .", "dir", "ls -la", "let me see it", "make it blue", "for me please", "Get-ChildItem | % { $_ }", "echo (1+2)", "why", "ask what is a class?", "theme dark", ".\\build\\main.exe"] {
                assert!(!is_code(language, line), "{line} in {mode:?}");
            }
        }
    }

    #[test]
    fn finds_the_line_of_an_error() {
        let summary = |mode: Mode, lines: &[&str]| {
            let mut problems = crate::runner::Problems::default();
            lines.iter().for_each(|line| {
                problems.add(line, said(mode, line));
            });
            problems.summary(1).join("|")
        };
        assert_eq!(summary(Mode::CSharp, &["Program.cs(1,8): error CS1733: Expected expression", "Program.cs(1,8): error CS1733: Expected expression", "Build FAILED."]), "x 1 error, 0 warnings|  First error CS1733 at Program.cs:1:8");
        assert_eq!(summary(Mode::CSharp, &["Unhandled exception. System.DivideByZeroException: Attempted", "   at Program.<Main>$(String[] args) in Program.cs:line 3"]), "x 1 error, 0 warnings|  First error DivideByZeroException at Program.cs:3");
        assert_eq!(summary(Mode::Cpp, &["main.cpp(2): error C2059: syntax error: ';'", "main.cpp(4): warning C4101: 'x'"]), "x 1 error, 1 warning|  First error C2059 at main.cpp:2");
        assert_eq!(summary(Mode::Cpp, &["src/main.cpp:3:5: error: expected ';'"]), "x 1 error, 0 warnings|  First error at src/main.cpp:3:5");
        assert_eq!(summary(Mode::Java, &["Main.java:1: error: illegal start of expression", "1 error"]), "x 1 error, 0 warnings|  First error at Main.java:1");
        let thrown = ["Exception in thread \"main\" java.lang.NumberFormatException: x", "\tat java.base/java.lang.Integer.parseInt(Integer.java:652)", "\tat Main.main(Main.java:4)"];
        assert_eq!(summary(Mode::Java, &thrown), "x 1 error, 0 warnings|  First error NumberFormatException at Main.java:4");
        assert_eq!(summary(Mode::JavaScript, &["main.js:2", "foo()", "^", "", "ReferenceError: foo is not defined", "    at Object.<anonymous> (main.js:2:1)"]), "x 1 error, 0 warnings|  First error ReferenceError at main.js:2");
        // Another language's errors mean nothing here, and Rust's stay with Rust.
        assert_eq!((said(Mode::Rust, "main.cpp(2): error C2059: x"), said(Mode::Python, "Main.java:1: error: x"), said(Mode::Cpp, "error[E0382]: x")), (None, None, None));
    }

    /// The same through Velora itself, with mistakes, a question and a package: cargo test real_mistakes -- --ignored --nocapture
    #[test]
    #[ignore = "needs Node.js, Java, .NET, a C++ compiler and the internet"]
    fn real_mistakes() {
        let all = folder("mistakes");
        let mut app = crate::App::new();
        for language in ALL.iter().filter(|language| language.missing().is_none()) {
            app.set_mode(language.mode);
            language.new_project(&all, language.words[language.words.len() - 1]).unwrap();
            let project = all.join(language.words[language.words.len() - 1]);
            std::env::set_current_dir(&project).unwrap();
            let programs = match language.mode {
                Mode::JavaScript => ["const rl = require('node:readline').createInterface({ input: process.stdin, output: process.stdout });\nrl.question('Name? ', n => { console.log('hi ' + n); rl.close(); });", "console.log(1);\nfoo();", "let = = 5;"],
                Mode::Java => ["import java.util.*;\npublic class Main { public static void main(String[] a) { System.out.print(\"Name? \"); System.out.println(\"hi \" + new Scanner(System.in).nextLine()); } }", "public class Main { public static void main(String[] a) {\n System.out.println(Integer.parseInt(\"x\")); } }", "public class Main { public static void main(String[] a) {\n int x = ; } }"],
                Mode::CSharp => ["Console.Write(\"Name? \"); Console.WriteLine(\"hi \" + Console.ReadLine());", "int z = 0;\nConsole.WriteLine(1 / z);", "int unused;\nint x = ;"],
                _ => ["#include <iostream>\n#include <string>\nint main() { std::string n; std::cout << \"Name? \"; std::cin >> n; std::cout << \"hi \" << n << \"\\n\"; }", "int main() {\n volatile int* p = nullptr;\n *p = 5; }", "int main() {\n int x = ;\n foo(); }"],
            };
            let mut lines = vec![("run", Some(programs[0])), ("run", Some(programs[1])), ("run", Some(programs[2])), ("check", None)];
            lines.push(match language.mode {
                Mode::JavaScript => ("add is-odd", None),
                Mode::CSharp => ("add Humanizer.Core", Some("Console.WriteLine(1);")),
                _ => ("version", None),
            });
            lines.extend([("packages", None), ("foo(5);", None), ("node x", None), ("dotnet run", None), ("cargo run", None)]);
            for (line, code) in lines {
                if let Some(code) = code {
                    std::fs::write(project.join(["Main.java", "Program.cs", "main.cpp", "main.js"].into_iter().find(|name| project.join(name).exists()).unwrap()), code).unwrap();
                }
                let before = app.lines.len();
                app.say(&format!("> {line}"), ratatui::style::Color::White);
                match app.read(line) {
                    Action::Shell(line) => app.shell(&line),
                    Action::Code(_, code) => app.shell(&language.typed(&code).unwrap()),
                    Action::Say(why) => app.say(&why, ratatui::style::Color::Reset),
                    other => println!("{other:?}"),
                }
                let mut asked = false;
                let started = std::time::Instant::now();
                while app.running.is_some() {
                    assert!(started.elapsed().as_secs() < 60, "{:?}", app.lines.last());
                    app.show_output();
                    if !asked && app.lines.last().is_some_and(|(line, _)| line.trim_end().ends_with("Name?")) {
                        app.running.as_mut().unwrap().send_line("Zoé");
                        asked = true;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                app.lines[before..].iter().for_each(|(line, color)| println!("{:<18} {line}", format!("{color:?}").chars().take(18).collect::<String>()));
            }
            println!();
        }
        std::env::set_current_dir(std::env::temp_dir()).unwrap();
        let _ = std::fs::remove_dir_all(&all);
    }

    /// The real tools, for whoever has them: cargo test real_programs -- --ignored --nocapture
    #[test]
    #[ignore = "needs Node.js, Java, .NET and a C++ compiler"]
    fn real_programs() {
        let all = folder("real ones"); // with a space, like many people's folders
        for language in &ALL {
            println!("===== {} ({:?})", language.name, language.version());
            if language.missing().is_some() {
                continue; // tried on the computers that have it
            }
            language.new_project(&all, "hello").unwrap();
            let project = all.join("hello");
            let run = |action: Action| {
                let Action::Shell(line) = action else { panic!("{action:?}") };
                let out = crate::os::shell(&line).current_dir(&project).stdin(Stdio::null()).output().unwrap();
                let text = [out.stdout, out.stderr].map(|text| String::from_utf8_lossy(&text).trim().to_string()).join("\n--\n");
                println!("[{:?}] {text}", out.status.code());
                (out.status.code(), text)
            };
            for (name, _, _) in language.commands.iter().filter(|(name, _, _)| ["run", "check", "build"].contains(name)) {
                println!("> {name}");
                let (code, text) = run(parse(language, name, &project));
                assert_eq!(code, Some(0));
                assert!(*name != "run" || text.starts_with("Hello, world!"), "{text}");
            }
            let hi = match language.mode {
                Mode::JavaScript => "const x = 5\nconsole.log(`é✓ ${x + 1}`)",
                Mode::Java => "int x = 5;\nSystem.out.println(\"é✓ \" + (x + 1));",
                Mode::CSharp => "int x = 5;\nConsole.WriteLine($\"é✓ {x + 1}\");",
                _ => "int x = 5;\ncout << \"é✓ \" << x + 1 << \"\\n\";",
            };
            for (code, want) in [(hi, "é✓ 6"), ("5 + 5", "10")] {
                assert!(matches!(parse(language, code, &project), Action::Code(..)));
                let (_, text) = run(Action::Shell(language.typed(code).unwrap()));
                assert!(text.starts_with(want), "{text}");
            }
            let left: Vec<String> = names_in(&project);
            println!("in the project: {left:?}");
            std::fs::rename(&project, all.join(language.words[language.words.len() - 1])).unwrap();
        }
        let _ = std::fs::remove_dir_all(&all);
    }
}
