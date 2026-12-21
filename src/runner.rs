// Runs one PowerShell command in the background, so the screen keeps updating
// (and keys keep working) while the command is busy.
//
// How: the program's output goes into pipes. Two helper threads read those pipes
// line by line and send each line over a channel. The main loop picks the lines
// up from the channel between key presses.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread;

use ratatui::style::Color;

/// A program that is running right now.
pub(crate) struct Running {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<(String, Color)>,
}

/// Starts `cmd` in PowerShell without waiting for it to finish.
// shortcut: pipes, not a pseudo-terminal, so programs don't see a real terminal (no colours,
// and a prompt without a newline shows only after you answer); use portable-pty if that matters.
pub(crate) fn start(cmd: &str) -> io::Result<Running> {
    let mut powershell = Command::new("powershell");
    powershell.args(["-NoProfile", "-Command", cmd]);
    spawn(powershell)
}

/// Starts any program (already given its arguments) the same way: piped, in the background.
pub(crate) fn spawn(mut command: Command) -> io::Result<Running> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let (sender, lines) = mpsc::channel();
    read_lines(child.stdout.take().expect("stdout is piped"), false, sender.clone());
    read_lines(child.stderr.take().expect("stderr is piped"), true, sender);
    Ok(Running { stdin: child.stdin.take(), child, lines })
}

/// Starts a thread that sends every line from `pipe` to the channel.
fn read_lines(pipe: impl Read + Send + 'static, is_stderr: bool, sender: Sender<(String, Color)>) {
    thread::spawn(move || {
        // Split on raw bytes: a program may print text that isn't valid UTF-8.
        for bytes in BufReader::new(pipe).split(b'\n') {
            let Ok(bytes) = bytes else { break };
            let line = String::from_utf8_lossy(&bytes).trim_end_matches('\r').to_string();
            let color = if is_stderr { stderr_color(&line) } else { Color::Reset };
            if sender.send((line, color)).is_err() {
                break; // nobody is listening any more
            }
        }
        // The sender is dropped here; when both threads are done the channel says "disconnected".
    });
}

/// cargo writes progress ("Compiling...") to stderr, so only colour real problems.
fn stderr_color(line: &str) -> Color {
    let line = line.trim_start();
    if line.starts_with("error") {
        Color::LightRed
    } else if line.starts_with("warning") {
        crate::ui::WARNING
    } else {
        Color::DarkGray
    }
}

impl Running {
    /// Moves new output lines into `out`. Returns the exit code once the program
    /// has ended and all of its output was read.
    pub(crate) fn poll(&mut self, out: &mut Vec<(String, Color)>) -> Option<i32> {
        loop {
            match self.lines.try_recv() {
                Ok(line) => out.push(line),
                Err(TryRecvError::Empty) => return None,
                // Both reader threads ended, so the program closed its output: it is done.
                Err(TryRecvError::Disconnected) => {
                    return Some(self.child.wait().map_or(-1, |status| status.code().unwrap_or(-1)));
                }
            }
        }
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

    /// Gives the program all of `text` as its input, then closes its input so it knows nothing more is coming.
    pub(crate) fn send_all(&mut self, text: String) {
        if let Some(mut stdin) = self.stdin.take() {
            // On a thread: a long text can fill the pipe, and waiting for the program to read it would freeze the screen.
            thread::spawn(move || {
                let _ = stdin.write_all(text.as_bytes());
                // `stdin` is dropped here, which closes the pipe.
            });
        }
    }

    /// Stops the program (Ctrl+C).
    pub(crate) fn stop(&mut self) {
        // child.kill() would only end PowerShell; taskkill /T also ends what it started (cargo, your program).
        let _ = Command::new("taskkill")
            .args(["/T", "/F", "/PID", &self.child.id().to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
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
    hiding: bool, // inside PowerShell's long "not recognized" error, which is hidden
}

impl Problems {
    /// Notes one output line. Returns false when the line should be hidden: PowerShell's long
    /// "is not recognized" error is replaced by one friendly line when the program ends (see main.rs).
    pub(crate) fn add(&mut self, line: &str) -> bool {
        let line = line.trim_start();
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
        if line.starts_with("error: could not compile") || line.starts_with("error: aborting") || line.contains(" generated ") {
            return true;
        }
        if line.starts_with("error") {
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
        if !self.code.is_empty() {
            lines.push(format!("  explain {} · click the --> line to open the file", self.code));
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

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
            problems.add(line);
        }
        assert_eq!(
            problems.summary(101),
            ["x 1 error, 1 warning", "  First error E0382 at src/main.rs:4:20", "  explain E0382 · click the --> line to open the file"]
        );
        assert_eq!(Problems::default().summary(1)[0], "x Failed (exit code 1)");
        assert_eq!(problems.unknown, None);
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
        .map(|line| problems.add(line))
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
        assert_eq!(stderr_color("warning: unused variable"), crate::ui::WARNING);
        assert_eq!(stderr_color("   Compiling hello v0.1.0"), Color::DarkGray);
    }

    #[test]
    fn runs_and_reads_input() {
        let mut running = start("$name = [Console]::In.ReadLine(); \"hi $name\"; exit 3").unwrap();
        running.send_line("Ferris");
        let (lines, code) = finish(&mut running);
        assert_eq!(lines, ["hi Ferris"]);
        assert_eq!(code, 3);
    }

    #[test]
    fn spawns_a_program_and_sends_all_its_input() {
        // `sort` reads until its input is closed, so this only ends if send_all closes stdin.
        let mut running = spawn(Command::new("sort")).unwrap();
        running.send_all("pear\napple \"quoted\"\n".to_string());
        let (lines, code) = finish(&mut running);
        assert_eq!(lines, ["apple \"quoted\"", "pear"]);
        assert_eq!(code, 0);
    }
}
