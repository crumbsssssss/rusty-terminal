# Rusty Terminal

A Windows terminal made for learning Rust: friendly errors, 15 themes, and Claude to help when you're stuck.

![Rusty Terminal after a failed run, with "Ask Claude about this"](docs/screenshot.png)

## Download

Get **[Rusty-Terminal-Setup.exe](https://github.com/crumbsssssss/rusty-terminal/releases/latest/download/Rusty-Terminal-Setup.exe)** and double-click it.
The setup page installs Rusty, makes a desktop shortcut and checks for Rust and Claude Code.

- Windows may say "Windows protected your PC" because the file isn't signed: click **More info → Run anyway**.
- You need [Rust](https://rustup.rs). The Claude features (`ask`, `why`, Ask Claude) need [Claude Code](https://claude.com/claude-code) with a Claude Pro or Max plan.
- Rusty tells you when a new version is out. Type `update` to get it.
- Uninstall it from **Settings → Apps → Installed apps**.

## What it does

- `new`, `run`, `build`, `check`, `test` and the other cargo commands, with errors in plain red and a short summary
- **Ask Claude about this** under every error, and `why` to explain the last one
- Click everything: past commands, the `-->` line of an error opens the file in VS Code
- 15 themes (`theme`); the desktop and taskbar icon follow the theme
- Shift+Tab switches between rust mode and claude mode, where you just type to talk to Claude
- Ctrl+R history search, a first-time guide (`guide`), `changelog` and `credits`

Type `help` inside Rusty for every command.

## Build it yourself

```powershell
cargo install --path .
```

## License

MIT, see [LICENSE](LICENSE). Made by Crumbs.
