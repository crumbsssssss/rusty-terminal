// Runs one command (PowerShell on Windows, sh elsewhere) in the background, so the screen keeps updating
// (and keys keep working) while the command is busy.
//
// How: the program's output goes into pipes. Two helper threads read those pipes
// line by line and send each line over a channel. The main loop picks the lines
// up from the channel between key presses.

use std::io::{self, Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use ratatui::style::Color;

use crate::languages::Said;

/// A program that is running right now.
pub(crate) struct Running {
    child: Child,
    stdin: Option<ChildStdin>,
    pieces: Receiver<Piece>,
    open: [Vec<u8>; 2],     // the unfinished line of the output, and of the errors
    asked: [bool; 2],       // that unfinished line was shown already, because the program waits for an answer
    last: Instant,          // when the last piece came
    session: bool,          // Python that waits for your next line: a \x01 on both outputs says a line is done
    done: [bool; 2],        // which of the two outputs said so
    pub(crate) names: Vec<String>, // the names you made in that session
    prompts: bool,          // show unfinished lines (not for Claude and Codex, whose lines are JSON)
}

/// A bit of output: a line, or the part of it that has come so far.
struct Piece {
    bytes: Vec<u8>,
    ended: bool, // the line is finished
    stderr: bool,
}

/// Starts `cmd` in the shell without waiting for it to finish.
// shortcut: pipes, not a pseudo-terminal, so programs don't see a real terminal (no colours);
// use portable-pty if that matters.
/// `apart`: with a console of its own, which nobody sees (Windows).
pub(crate) fn start(cmd: &str, apart: bool) -> io::Result<Running> {
    let mut shell = crate::os::shell(cmd);
    if apart {
        crate::os::own_console(&mut shell);
    }
    let mut running = spawn(shell)?;
    running.prompts = true;
    Ok(running)
}

/// Starts any program (already given its arguments) the same way: piped, in the background.
pub(crate) fn spawn(mut command: Command) -> io::Result<Running> {
    crate::os::own_session(&mut command);
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let (sender, pieces) = mpsc::channel();
    read_lines(child.stdout.take().expect("stdout is piped"), false, sender.clone());
    read_lines(child.stderr.take().expect("stderr is piped"), true, sender);
    Ok(Running { stdin: child.stdin.take(), child, pieces, open: Default::default(), asked: [false; 2], last: Instant::now(), prompts: false, session: false, done: [false; 2], names: Vec::new() })
}

/// Starts a program that stays: it gets a line, answers it, and waits for the next one.
pub(crate) fn spawn_session(command: Command) -> io::Result<Running> {
    Ok(Running { session: true, prompts: true, ..spawn(command)? })
}

/// Starts a thread that sends everything from `pipe` to the channel, in lines and parts of lines.
fn read_lines(mut pipe: impl Read + Send + 'static, stderr: bool, sender: Sender<Piece>) {
    thread::spawn(move || {
        let mut buffer = [0; 8192];
        while let Ok(size @ 1..) = pipe.read(&mut buffer) {
            for part in buffer[..size].split_inclusive(|byte| *byte == b'\n') {
                let ended = part.ends_with(b"\n");
                let bytes = part.strip_suffix(b"\n").unwrap_or(part).to_vec();
                if sender.send(Piece { bytes, ended, stderr }).is_err() {
                    return; // nobody is listening any more
                }
            }
        }
        // The sender is dropped here; when both threads are done the channel says "disconnected".
    });
}

/// cargo writes progress ("Compiling...") to stderr, so only colour real problems.
fn stderr_color(line: &str) -> Color {
    let line = line.trim_start();
    let python = line.starts_with("Traceback (most recent") || crate::python::error_name(line).is_some();
    if line.starts_with("error") || line.starts_with("warning") || python {
        Color::LightRed
    } else {
        Color::DarkGray
    }
}

impl Running {
    /// Moves new output lines into `out`. Returns the exit code once the program
    /// has ended and all of its output was read.
    pub(crate) fn poll(&mut self, out: &mut Vec<(String, Color)>) -> Option<i32> {
        loop {
            match self.pieces.try_recv() {
                Ok(piece) => {
                    let i = piece.stderr as usize;
                    self.last = Instant::now();
                    self.open[i].extend(piece.bytes);
                    if self.session && piece.ended && let Some(at) = self.open[i].iter().position(|byte| *byte == 1) {
                        let names = String::from_utf8_lossy(&self.open[i].split_off(at)[1..]).trim().to_string();
                        if i == 0 {
                            self.names = names.split(' ').filter(|name| !name.is_empty()).map(str::to_string).collect();
                        }
                        // print("x", end="") leaves a line without an end.
                        if !std::mem::take(&mut self.asked[i]) && !self.open[i].is_empty() {
                            out.push(self.take_line(i));
                        }
                        self.open[i].clear();
                        self.done[i] = true;
                        if self.done == [true; 2] {
                            self.done = [false; 2];
                            return Some(0);
                        }
                        continue;
                    }
                    // (An empty rest of a line that was shown already isn't a line of its own.)
                    if piece.ended && !(std::mem::take(&mut self.asked[i]) && self.open[i].is_empty()) {
                        out.push(self.take_line(i));
                    }
                }
                // "Your name? " without a new line: the program waits for you, so show it now.
                Err(TryRecvError::Empty) => {
                    if self.prompts && self.last.elapsed() > Duration::from_millis(200) {
                        self.show_open(out);
                    }
                    return None;
                }
                // Both reader threads ended, so the program closed its output: it is done.
                Err(TryRecvError::Disconnected) => {
                    self.show_open(out);
                    return Some(self.child.wait().map_or(-1, |status| status.code().unwrap_or(-1)));
                }
            }
        }
    }

    fn take_line(&mut self, i: usize) -> (String, Color) {
        // Bytes until here: a program may print text that isn't valid UTF-8.
        let line = String::from_utf8_lossy(&std::mem::take(&mut self.open[i])).trim_end_matches('\r').to_string();
        let color = if i == 1 { stderr_color(&line) } else { Color::Reset };
        (line, color)
    }

    fn show_open(&mut self, out: &mut Vec<(String, Color)>) {
        for i in 0..2 {
            if !self.open[i].is_empty() {
                out.push(self.take_line(i));
                self.asked[i] = true;
            }
        }
    }

    /// Is this the Python that stays open for your next line?
    pub(crate) fn stays(&mut self) -> bool {
        self.session && matches!(self.child.try_wait(), Ok(None))
    }

    pub(crate) fn was_session(&self) -> bool {
        self.session
    }

    /// Closes the program's input, so it knows nothing more is coming.
    pub(crate) fn close_input(&mut self) {
        self.stdin = None;
    }

    /// Types one line into the program, as if you typed it in its own terminal.
    pub(crate) fn send_line(&mut self, line: &str) {
        if let Some(stdin) = &mut self.stdin {
            // An error only means the program no longer reads input; nothing to do about it.
            let _ = writeln!(stdin, "{line}");
        }
    }

    /// Stops the program (Ctrl+C).
    pub(crate) fn stop(&mut self) {
        // child.kill() would only end the shell; this also ends what it started (cargo, your program).
        crate::os::stop_all(self.child.id());
    }
}

/// Counts the errors and warnings in compiler output, and remembers where the first error is.
#[derive(Default)]
pub(crate) struct Problems {
    errors: usize,
    warnings: usize,
    code: String,  // the first error's code, e.g. E0382
    place: String, // the first error's file:line:column
    pub(crate) unknown: Option<String>, // a word PowerShell said "is not recognized", e.g. cargos
    python: String, // the last file and line a Python error named
    seen: Vec<String>, // the errors of the newer languages, as some say them twice
    hiding: bool, // inside PowerShell's long "not recognized" error, which is hidden
}

impl Problems {
    /// Notes one output line. Returns false when the line should be hidden: PowerShell's long
    /// "is not recognized" error is replaced by one friendly line when the program ends (see main.rs).
    pub(crate) fn add(&mut self, line: &str, said: Option<Said>) -> bool {
        let line = line.trim_start();
        // JavaScript, Java, C# and C++ (see languages.rs).
        if let Some(said) = said {
            if said == Said::Noise {
                return false;
            }
            if self.seen.iter().any(|seen| seen == line) && !matches!(said, Said::Place(_)) {
                return false; // C# says each error twice
            }
            self.seen.push(line.to_string());
            match said {
                Said::Noise => {}
                Said::Warning => self.warnings += 1,
                Said::Place(place) if self.errors == 0 => self.python = place,
                Said::Place(place) if self.errors == 1 && self.place.is_empty() => self.place = place,
                Said::Place(_) => {}
                Said::Error { code, place } => {
                    self.errors += 1;
                    if self.errors == 1 {
                        (self.code, self.place) = (code, place.unwrap_or_else(|| std::mem::take(&mut self.python)));
                    }
                }
            }
            return true;
        }
        // sh says it in one line: "sh: 1: cargos: not found" or "sh: cargos: command not found".
        if let Some(said) = line.strip_prefix("sh: ").filter(|_| !crate::os::WINDOWS).and_then(|said| said.strip_suffix("not found")) {
            let word = said.trim_end_matches("command ").trim_end_matches(": ").rsplit(": ").next().unwrap_or("");
            self.unknown.get_or_insert(word.to_string());
            return false;
        }
        // "cargos : The term 'cargos' is not recognized as the name of a cmdlet, ..."
        if line.contains("is not recognized as the name of a") {
            let word = line.split('\'').nth(1).unwrap_or("");
            self.unknown.get_or_insert(word.to_string());
            self.hiding = true;
            return false;
        }
        // The details under it: "...try again.", "At line:1 char:1", "+ cargos", "+ ~~~~~~", "+ CategoryInfo ...".
        // Only lines shaped like those are hidden, so a program's own output is never lost.
        let detail = line.is_empty() || line.starts_with("At ") || line.starts_with("+ ") || line.contains("try again.");
        if self.hiding && detail {
            self.hiding = !line.starts_with("+ FullyQualifiedErrorId");
            return false;
        }
        self.hiding = false;
        // cargo's closing lines ("could not compile", "generated 1 warning") are not new problems.
        if line.starts_with("error: could not compile") || line.starts_with("error: aborting") || line == "error: compilation failed" || line.contains(" generated ") {
            return true;
        }
        // Python: `File "main.py", line 4` lines, and then the error itself, like "ValueError: bad number".
        if let Some((_, place)) = crate::python::place_in(line) {
            // Your own files without the long way to them: main.py:4.
            let here = std::env::current_dir().map(|dir| format!("{}{}", dir.display(), std::path::MAIN_SEPARATOR)).unwrap_or_default();
            self.python = place.replacen(&here, "", 1);
        } else if !self.python.is_empty() && let Some(name) = crate::python::error_name(line) {
            self.errors += 1;
            if self.errors == 1 {
                (self.code, self.place) = (name.to_string(), std::mem::take(&mut self.python));
            }
        } else if line.starts_with("error") {
            self.errors += 1;
            if self.errors == 1 {
                self.code = line.strip_prefix("error[").and_then(|rest| rest.split(']').next()).unwrap_or("").to_string();
            }
        } else if line.starts_with("warning") {
            self.warnings += 1;
        } else if let Some(place) = line.strip_prefix("--> ") {
            if self.errors == 1 && self.place.is_empty() {
                self.place = place.to_string();
            }
        }
        true
    }

    /// The lines that point out what went wrong, after a program failed with `exit_code`.
    pub(crate) fn summary(&self, exit_code: i32) -> Vec<String> {
        let plural = |n: usize, word: &str| format!("{n} {word}{}", if n == 1 { "" } else { "s" });
        let mut lines = vec![if self.errors + self.warnings > 0 {
            format!("x {}, {}", plural(self.errors, "error"), plural(self.warnings, "warning"))
        } else {
            format!("x Failed (exit code {exit_code})")
        }];
        if !self.place.is_empty() {
            lines.push(format!("  First error {}at {}", if self.code.is_empty() { String::new() } else { format!("{} ", self.code) }, self.place));
        }
        if self.code.starts_with(|c: char| c == 'E') && self.code.ends_with(|c: char| c.is_ascii_digit()) {
            lines.push(format!("  explain {} · click the --> line to open the file", self.code));
        } else if !self.code.is_empty() && self.seen.is_empty() {
            lines.push("  click the File line to open the file".into());
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::WINDOWS;

    #[test]
    fn a_word_nobody_knows_and_stopping_everything() {
        if !WINDOWS {
            for said in ["sh: 1: cargos: not found", "sh: cargos: command not found", "sh: line 1: cargos: command not found"] {
                let mut problems = Problems::default();
                assert!(!problems.add(said, None));
                assert_eq!(problems.unknown.as_deref(), Some("cargos"));
            }
        }
        // The shell starts another program, which holds the output open: stop has to end that one too.
        let mut running = start(if WINDOWS { "'go'; ping -n 60 127.0.0.1" } else { "echo go; sleep 60; echo no" }, false).unwrap();
        let (mut out, started) = (Vec::new(), Instant::now());
        while out.is_empty() && started.elapsed() < Duration::from_secs(20) {
            running.poll(&mut out);
            thread::sleep(Duration::from_millis(20));
        }
        running.stop();
        let (lines, code) = finish(&mut running);
        assert!(code != 0 && !lines.contains(&"no".to_string()), "{lines:?} {code}");
    }

    #[test]
    fn counts_problems_and_finds_the_first_error() {
        let mut problems = Problems::default();
        for line in [
            "warning: unused variable: `x`",
            "  --> src/main.rs:2:9",
            "error[E0382]: borrow of moved value: `a`",
            " --> src/main.rs:4:20",
            "error: could not compile `hello` (bin \"hello\") due to 1 previous error; 1 warning emitted",
        ] {
            problems.add(line, None);
        }
        assert_eq!(
            problems.summary(101),
            ["x 1 error, 1 warning", "  First error E0382 at src/main.rs:4:20", "  explain E0382 · click the --> line to open the file"]
        );
        assert_eq!(Problems::default().summary(1)[0], "x Failed (exit code 1)");
        assert_eq!(problems.unknown, None);
    }

    #[test]
    fn finds_the_line_of_a_python_error() {
        let mut problems = Problems::default();
        for line in ["Traceback (most recent call last):", "  File \"main.py\", line 4, in <module>", "    int(\"x\")", "ValueError: invalid literal"] {
            problems.add(line, None);
        }
        assert_eq!(problems.summary(1), ["x 1 error, 0 warnings", "  First error ValueError at main.py:4", "  click the File line to open the file"]);
    }

    #[test]
    fn shows_a_question_before_you_answer_it() {
        let mut running = start(if WINDOWS { "[Console]::Write('Your name? '); $name = [Console]::In.ReadLine(); \"hi $name\"" } else { "printf 'Your name? '; read name; echo \"hi $name\"" }, false).unwrap();
        let (mut out, deadline) = (Vec::new(), Instant::now() + Duration::from_secs(20));
        while out.is_empty() && Instant::now() < deadline {
            running.poll(&mut out);
            thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(out[0].0, "Your name? ");
        running.send_line("Ferris");
        assert_eq!(finish(&mut running).0, ["hi Ferris"]);
    }

    #[test]
    fn hides_powershells_long_not_recognized_error() {
        let mut problems = Problems::default();
        let shown: Vec<bool> = [
            "cargos : The term 'cargos' is not recognized as the name of a cmdlet, function, script file, or operable program. Check",
            "the spelling of the name, or if a path was included, verify that the path is correct and try again.",
            "At line:1 char:1",
            "+ cargos",
            "+ ~~~~~~",
            "    + CategoryInfo          : ObjectNotFound: (cargos:String) [], CommandNotFoundException",
            "    + FullyQualifiedErrorId : CommandNotFoundException",
            "",
            "hello from the next command",
        ]
        .iter()
        .map(|line| problems.add(line, None))
        .collect();
        assert_eq!(shown, [false, false, false, false, false, false, false, true, true]);
        assert_eq!(problems.unknown.as_deref(), Some("cargos"));
    }

    /// Polls until the program ends (or 20 seconds pass) and returns its lines and exit code.
    fn finish(running: &mut Running) -> (Vec<String>, i32) {
        let mut out = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            if let Some(code) = running.poll(&mut out) {
                return (out.into_iter().map(|(text, _)| text).collect(), code);
            }
            thread::sleep(Duration::from_millis(20));
        }
        panic!("program did not finish");
    }

    #[test]
    fn colours_stderr() {
        assert_eq!(stderr_color("error[E0382]: borrow of moved value"), Color::LightRed);
        assert_eq!(stderr_color("warning: unused variable"), Color::LightRed);
        assert_eq!(stderr_color("   Compiling hello v0.1.0"), Color::DarkGray);
    }

    #[test]
    fn runs_and_reads_input() {
        let mut running = start(if WINDOWS { "$name = [Console]::In.ReadLine(); \"hi $name\"; exit 3" } else { "read name; echo \"hi $name\"; exit 3" }, false).unwrap();
        running.send_line("Ferris");
        let (lines, code) = finish(&mut running);
        assert_eq!(lines, ["hi Ferris"]);
        assert_eq!(code, 3);
    }

    #[test]
    fn spawns_a_program_and_sends_all_its_input() {
        // `sort` reads until its input is closed, so this only ends if close_input closes stdin.
        let mut running = spawn(Command::new("sort")).unwrap();
        running.send_line("pear\napple \"quoted\"");
        running.close_input();
        let (lines, code) = finish(&mut running);
        assert_eq!(lines, ["apple \"quoted\"", "pear"]);
        assert_eq!(code, 0);
    }
}
