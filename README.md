![Velora](docs/banner.png)

# Velora Terminal

A terminal for Windows, Linux and macOS, made for learning Rust (and Python): friendly errors, 17 themes, and Claude or ChatGPT to help when you're stuck.

![Velora Terminal after a failed run, with "Ask Claude about this"](docs/screenshot.png)

## Download

### Windows

Get the setup .exe from the **[latest release](https://github.com/crumbsssssss/velora-terminal/releases/latest)** and double-click it.
The setup page installs Velora, makes a desktop shortcut and checks for Rust and Claude Code.

- Windows may say "Windows protected your PC" because the file isn't signed: click **More info → Run anyway**.
- Uninstall it from **Settings → Apps → Installed apps**.

### Linux

Paste this in a terminal. It puts Velora in `~/.local/bin` and opens the setup page, which adds it to your apps menu.

```sh
mkdir -p ~/.local/bin && curl -L https://github.com/crumbsssssss/velora-terminal/releases/latest/download/velora-linux-$(uname -m).tar.gz | tar xz -C ~/.local/bin && ~/.local/bin/velora --setup
```

### macOS

Paste this in Terminal. It puts Velora in `~/.local/bin` and opens the setup page, which puts "Velora Terminal" on your desktop.

```sh
mkdir -p ~/.local/bin && curl -L https://github.com/crumbsssssss/velora-terminal/releases/latest/download/velora-macos-$(uname -m).tar.gz | tar xz -C ~/.local/bin && ~/.local/bin/velora --setup
```

On Linux and macOS, `~/.local/bin/velora --uninstall` removes it again.

### Everywhere

- You need [Rust](https://rustup.rs). The Claude features (`ask`, `why`, Ask Claude) need [Claude Code](https://claude.com/claude-code) with a Claude Pro or Max plan. Without a paid plan, Velora opens your question in the free Claude app instead, where you can use Haiku and Sonnet.
- The ChatGPT features (`askcodex`, codex mode) need [Codex](https://openai.com/codex) signed in with ChatGPT. Without it they stay hidden.
- Python mode needs [Python](https://www.python.org/downloads/), JavaScript mode [Node.js](https://nodejs.org/en/download), Java mode a [JDK](https://adoptium.net), C# mode the [.NET SDK](https://dotnet.microsoft.com/download), and C++ mode a C++ compiler (on Windows the [Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/)). You only need the ones you use.
- Velora tells you when a new version is out. Type `update` to get it, or `downgrade` to go back to an older one.
- Changed to another system? Type `downloads` to get Velora for it.

## What it does

- `new`, `run`, `build`, `check`, `test` and the other cargo commands, with errors in plain red and a short summary
- **Ask AI about this** under every error, and `why` to explain the last one. With both Claude and Codex, you pick who answers
- Click everything: past commands, the `-->` line of an error opens the file in VS Code
- 17 themes (`theme`), one with your own colours; the desktop and taskbar icon follow the theme
- `logo PICTURE` puts your own picture as the logo
- Shift+Tab (or a click on the mode) goes through rust, python, javascript, java, c# and c++ mode, then claude and codex mode (if you have them). Each language works only in its own projects. In claude and codex mode you just type to talk
- Claude and Codex ask before they change a file or run a command, and `undo` takes the change back (`redo` makes it again). You can run other commands while they work; Esc twice stops them
- Claude and Codex can work at the same time: ask one while the other is busy, or pick **Both**. They can send each other messages, and you see them (`Claude → Codex: …`)
- `agents TASK` lets Claude or Codex put a few helper agents on a task at the same time. You see what each one does, and what they and the AI say to each other. Click one to open its page, with its whole chat and all its work
- Just type while they're busy to say more (no `ask` needed): it waits and goes when the answer is done. **send now** stops the answer and sends that one right away
- Click a command to run it (in the Tab list, `help`, an answer, or one you ran before), and click any link, file or folder to open it
- Ctrl+R history search, a first-time guide (`guide`), `changelog` and `credits`

Type `help` inside Velora for every command.

## Python mode

Type Python and it runs: `print("Hello")`, `x = 5`, `for i in range(3): print(i)`. Paste a whole program and it runs too. Names you make stay until you close Velora, and Tab lists
every word of Python with what it does.

`new`, `run`, `check`, `test`, `add` and `remove` work for Python here too. Every project gets its own `.venv`, so packages never mix with
another project or with Rust. In rust mode those same words belong to cargo, and Velora tells you when you're in the wrong one.

<img src="docs/community.png" width="96" alt="Velora community">

## Community

Type `community` to see projects, plugins and extensions other people made, and `submit` to send in your own. Each one says which language it's for (Rust, Python or any); Velora finds that out from the files.

- A **project** is a Rust or Python project, ready to `run`.
- A **plugin** adds commands. `newplugin NAME` makes one: a folder with a `velora-plugin.json`.
- An **extension** is a look: a file of colours, with no code.

Submitting opens a GitHub issue. A scan checks the zip, and it is only listed after a person approved it. Velora then checks that it is that exact
file and scans it again on your computer, with Windows Defender too on Windows, before you can use it. `scan ZIP` does this for any zip.
**A scan can miss things, so only run code from people you trust.**

## Build it yourself

```sh
cargo install --path .
```

## License

MIT, see [LICENSE](LICENSE). Made by Crumbs.
