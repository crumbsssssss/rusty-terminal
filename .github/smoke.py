"""Uses Velora like a person would, on Linux and macOS: installs it, types commands and looks at the screen.
GitHub runs this (see workflows/build.yml).

python3 smoke.py velora-linux-x86_64.tar.gz      (needs: pip install pyte)
"""
import fcntl, os, pty, shutil, struct, subprocess, sys, tempfile, termios, threading, time
import pyte

COLUMNS, ROWS = 120, 40
MAC = sys.platform == "darwin"
home = os.path.realpath(tempfile.mkdtemp())
tools = os.path.join(home, "tools")
opened = os.path.join(home, "opened.txt")
os.makedirs(tools)
if MAC:
    os.makedirs(os.path.join(home, "Desktop"))
# Pretend openers, so nothing really opens: they write down what they were asked.
for name in ["xdg-open", "open", "pbcopy", "code"]:
    path = os.path.join(tools, name)
    with open(path, "w") as file:
        file.write(f'#!/bin/sh\necho "{name} $*" >> "{opened}"\n')
    os.chmod(path, 0o755)

env = {k: v for k, v in os.environ.items() if k not in ("GITHUB_TOKEN", "GH_TOKEN", "XDG_DATA_HOME")}
real = os.path.expanduser("~")
env.update(HOME=home, TERM="xterm-256color", COLORTERM="truecolor", PATH=tools + ":" + env["PATH"])
env.setdefault("RUSTUP_HOME", os.path.join(real, ".rustup"))
env.setdefault("CARGO_HOME", os.path.join(real, ".cargo"))


def fail(why, screen=""):
    print(f"x {why}\n--- screen\n{screen}\n---")
    sys.exit(1)


def ok(what):
    print("ok", what)


class Term:
    def __init__(self, *command):
        self.screen = pyte.Screen(COLUMNS, ROWS)
        self.stream = pyte.ByteStream(self.screen)
        self.pid, self.fd = pty.fork()
        if self.pid == 0:
            os.chdir(home)
            time.sleep(0.3)  # until the window has its size
            os.execvpe(command[0], command, env)
        fcntl.ioctl(self.fd, termios.TIOCSWINSZ, struct.pack("HHHH", ROWS, COLUMNS, COLUMNS * 10, ROWS * 20))
        threading.Thread(target=self.read, daemon=True).start()

    def read(self):
        while True:
            try:
                data = os.read(self.fd, 65536)
            except OSError:
                return
            if not data:
                return
            # What pyte doesn't do, but every real terminal does: a clean second screen, and saying where the cursor is.
            self.stream.feed(data.replace(b"\x1b[?1049h", b"\x1b[2J\x1b[H"))
            if b"\x1b[6n" in data:
                self.send(f"\x1b[{self.screen.cursor.y + 1};{self.screen.cursor.x + 1}R")

    def text(self):
        return "\n".join(line.rstrip() for line in self.screen.display).strip("\n")

    def send(self, keys):
        os.write(self.fd, keys.encode())

    def type(self, line):
        for letter in line:  # not all at once: that would be pasting
            self.send(letter)
            time.sleep(0.03)
        time.sleep(0.2)
        self.send("\r")
        time.sleep(0.3)

    def see(self, what, seconds=20):
        end = time.time() + seconds
        while time.time() < end:
            if what in self.text():
                return
            time.sleep(0.1)
        fail(f"never saw {what!r}", self.text())

    def click(self, what):
        for y, line in enumerate(self.screen.display):
            x = line.rfind(what)
            if x >= 0:
                for end in "Mm":
                    self.send(f"\x1b[<0;{x + 2};{y + 1}{end}")
                    time.sleep(0.1)
                return
        fail(f"nothing to click: {what!r}", self.text())


def wrote(what, seconds=5):
    end = time.time() + seconds
    while time.time() < end:
        if os.path.exists(opened) and what in open(opened).read():
            return
        time.sleep(0.1)
    fail(f"nothing opened with {what!r}", open(opened).read() if os.path.exists(opened) else "(nothing at all)")


# Install it the way the README says.
bin_folder = os.path.join(home, ".local", "bin")
os.makedirs(bin_folder)
subprocess.run(["tar", "-xzf", os.path.abspath(sys.argv[1]), "-C", bin_folder], check=True)
velora = os.path.join(bin_folder, "velora")

term = Term(velora, "--setup")
term.see("Enter  open Velora Terminal")
print(term.text(), "\n")
launcher = os.path.join(home, "Desktop/Velora Terminal.command" if MAC else ".local/share/applications/velora-terminal.desktop")
if not os.path.exists(launcher):
    fail("no launcher", term.text())
print(open(launcher).read())
ok("setup page and launcher")
term.send("\r")
term.see("rust mode")
time.sleep(1)
print(term.text(), "\n")

term.type("pwd")
term.see(home)
ok("pwd")
term.type("cd rust-practice")
term.type("clear")  # so the next "Ran for" is this one
term.type("new hello")
term.see("Ran for", 60)
term.type("cd hello")
term.type("clear")
term.type("ls")
term.see("Cargo.toml")
term.click("Cargo.toml")
wrote("code --goto " + os.path.join(home, "rust-practice/hello/Cargo.toml"))
ok("ls, and a click on a file opens VS Code")
term.type("run")
term.see("Hello, world!", 90)
ok("run")
term.type("clear")
term.type("cargos build")
term.see("'cargos' isn't a command")
ok("a misspelled command")

term.type("clear")
term.type("echo started; sleep 300; echo not-stopped")
time.sleep(1.5)
term.send("\x03")  # Ctrl+C must not stop anything
time.sleep(1)
if "Ran for" in term.text():
    fail("Ctrl+C stopped it", term.text())
term.send("\x1b")
time.sleep(0.3)
term.send("\x1b")
term.see("Ran for", 10)
if subprocess.run(["pgrep", "-f", "^sleep 300"], capture_output=True).stdout:
    fail("sleep is still running", term.text())
ok("Ctrl+C stops nothing, Esc twice stops the command and what it started")

term.type("clear")
term.type("downloads")
term.see("Pick it")
print(term.text(), "\n")
term.send("w")
wrote("velora-terminal#windows")
term.see("Opening Velora for Windows")
ok("the downloads page")

term.type("cd ..")
term.type("python")
term.see("python mode")
term.type("print(6 * 7)")
term.see("42")
term.type("new snake")
time.sleep(1)
term.type("cd snake")
term.type("clear")
term.type("run")
term.see("Hello, world!")
ok("python mode")
term.type("rust")
term.type("cd ../hello")
term.type("clear")
term.type("share")
term.see("Zipped hello")
term.type("scan " + os.path.join(home, "Desktop" if MAC else "", "hello.zip"))
term.see("No known dangers")
ok("share and scan")
print(term.text(), "\n")

term.type("exit")
end = time.time() + 10
while os.waitpid(term.pid, os.WNOHANG) == (0, 0):
    if time.time() > end:
        fail("exit didn't close it", term.text())
    time.sleep(0.1)
ok("exit")

term = Term(velora, "--uninstall")
term.see("Uninstall Velora Terminal?")
term.send("\r")
term.see("is uninstalled")
term.send("\r")
time.sleep(0.5)
if os.path.exists(velora) or os.path.exists(launcher):
    fail("something is left after uninstalling", term.text())
if not os.path.exists(os.path.join(home, "rust-practice/hello/Cargo.toml")):
    fail("uninstalling touched your projects!")
ok("uninstall")
shutil.rmtree(home, ignore_errors=True)
print("Everything works.")
