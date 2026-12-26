<div align="center">

<p><img src="docs/assets/logo.svg" alt="MuttonText logo" width="96" height="96"></p>

# MuttonText

**Type a short keyword, get the full text. Free, open-source text expansion for Linux and macOS.**

[![CI](https://github.com/Muminur/MuttonText/actions/workflows/build-and-test.yml/badge.svg?branch=main)](https://github.com/Muminur/MuttonText/actions/workflows/build-and-test.yml)
[![Latest release](https://img.shields.io/github/v/release/Muminur/MuttonText?label=release)](https://github.com/Muminur/MuttonText/releases/latest)
[![License: MIT](https://img.shields.io/github/license/Muminur/MuttonText)](LICENSE)
[![Platforms: Linux and macOS](https://img.shields.io/badge/platforms-Linux%20%7C%20macOS-4b5563)](#platform-support)
<br>
[![Tauri 2](https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri&logoColor=white)](https://tauri.app/)
[![Rust](https://img.shields.io/badge/Rust-1.85%2B-B7410E?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![React 18](https://img.shields.io/badge/React-18-087EA4?logo=react&logoColor=white)](https://react.dev/)

<p><img src="docs/assets/hero.svg" alt="The typed keyword mysig turns into a four-line email signature" width="880"></p>

</div>

MuttonText is a desktop app that watches for keywords you define and replaces them with longer text: signatures, addresses, replies, code, anything you type often. A keyword and its text are called a **combo**. Combos live in plain JSON files on your computer.

<!-- screenshots:placeholder -->

## Contents

- [Features](#features)
- [Quick start](#quick-start)
- [Installation](#installation)
- [Using MuttonText](#using-muttontext): [matching](#matching), [groups](#groups), [paste methods](#paste-methods), [excluded applications](#excluded-applications), [import and export](#import-and-export), [backups and recovery](#backups-and-recovery), [variables (next release)](#variables), [shortcuts](#shortcuts), [data folder](#data-folder)
- [How it works](#how-it-works)
- [Platform support](#platform-support), [known limitations](#known-limitations) and [what is not yet available](#not-yet-available)
- [Troubleshooting](#troubleshooting)
- [Build from source](#build-from-source)
- [Integrations](#integrations), [contributing](#contributing) and [license](#license)

## Features

<table>
  <tr>
    <td width="33%" valign="top"><b>⌨️ Keyword to snippet</b><br>The snippet appears as soon as you type the last character of its keyword. No trigger key is needed.</td>
    <td width="33%" valign="top"><b>🧩 Variables (next release)</b><br>Insert the date, the time, your clipboard text or another combo with <code>#{...}</code>. <!-- next-release --></td>
    <td width="33%" valign="top"><b>🎯 Strict or loose matching</b><br>Choose for each combo: only when the keyword stands alone, or also at the end of a longer word.</td>
  </tr>
  <tr>
    <td valign="top"><b>🗂️ Groups</b><br>Keep combos in named groups, switch a whole group on or off, and search names, keywords and snippets.</td>
    <td valign="top"><b>🔁 Import and export</b><br>Import from Beeftext, TextExpander CSV or MuttonText JSON. Export to JSON or CSV.</td>
    <td valign="top"><b>💾 Backups and recovery</b><br>Automatic and manual backups. If the library file is damaged, the newest backup is restored at startup.</td>
  </tr>
  <tr>
    <td valign="top"><b>🚫 Excluded applications</b><br>On Linux with X11, list the apps where keywords should not expand.</td>
    <td valign="top"><b>🎨 Light and dark themes</b><br>Pick light or dark, or follow the system setting.</td>
    <td valign="top"><b>🔒 Local data</b><br>No account and no telemetry. The app's only network request is the update check you start yourself.</td>
  </tr>
</table>

## Quick start

1. **Install the app.** Download the package for your system from the [latest release](https://github.com/Muminur/MuttonText/releases/latest) and follow the [installation steps](#installation).
2. **Let it see your typing.** On macOS, allow MuttonText under both **Accessibility** and **Input Monitoring** in System Settings → Privacy & Security. On Linux, use an X11 session.
3. **Create a combo.** Click **New Combo**, enter a name, the keyword `mysig` and a snippet such as your email signature, and save. Now type `mysig` in a text field of any other app.

> [!IMPORTANT]
> Keep MuttonText open while you work; you can minimize the window. Closing the window quits the app, and expansion stops.

## Installation

Every package is on the [Releases page](https://github.com/Muminur/MuttonText/releases/latest). Linux packages are for 64-bit Intel and AMD processors. The macOS package is for Apple Silicon.

<details>
<summary><b>Debian and Ubuntu (.deb)</b></summary>

Download the `.deb` file, then run this in the download folder:

```bash
sudo apt install ./MuttonText_*_amd64.deb
```

`apt` also installs `xdotool`, which MuttonText needs. The package is called `mutton-text`; the command is `muttontext`. CI builds and installs the package on Ubuntu 22.04 and 24.04.

</details>

<details>
<summary><b>Fedora (.rpm)</b></summary>

Download the `.rpm` file, then run this in the download folder:

```bash
sudo dnf install ./MuttonText-*.x86_64.rpm
```

`dnf` also installs `xdotool`. The package is called `mutton-text`; the command is `muttontext`.

</details>

<details>
<summary><b>Other Linux distributions (AppImage)</b></summary>

An AppImage cannot install dependencies, so install `xdotool` with your package manager first. Then run this in the download folder:

```bash
chmod +x MuttonText_*_amd64.AppImage
./MuttonText_*_amd64.AppImage
```

If your system has no FUSE 2, start it with `--appimage-extract-and-run`.

</details>

<details>
<summary><b>macOS 12 or later, Apple Silicon (.dmg)</b></summary>

1. Open the `.dmg` and drag MuttonText to Applications.
2. The app is not signed with an Apple Developer ID or notarized, so macOS may refuse to open it. If you trust the download, remove the quarantine flag:

   ```bash
   xattr -dr com.apple.quarantine /Applications/MuttonText.app
   ```

3. Open MuttonText and allow it in System Settings → Privacy & Security. **Accessibility** lets it delete the keyword and insert the snippet. **Input Monitoring** lets it see the keys you type. The banner in the app only checks Accessibility, so check Input Monitoring yourself.

</details>

<details>
<summary><b>Update or uninstall</b></summary>

**Update:** open Preferences → Updates and click **Check for Updates**. If there is a newer release, **Download Update** opens the download in your browser, and you install it over the old version. On Linux this button prefers the AppImage, so get `.deb` and `.rpm` updates from the [Releases page](https://github.com/Muminur/MuttonText/releases/latest).

**Uninstall:** if **Start at login** is on, turn it off in Preferences → Appearance first. Then:

- `.deb`: `sudo apt remove mutton-text`
- `.rpm`: `sudo dnf remove mutton-text`
- AppImage: delete the file
- macOS: move MuttonText.app to the Trash

Your combos stay on disk. To delete them too, along with your preferences and all backups, remove the [data folder](#data-folder).

</details>

## Using MuttonText

### Matching

A combo expands on the last character of its keyword, so you do not type a space after it.

| Mode                 | Expands when                                                     | With the keyword `eml`     |
| -------------------- | ---------------------------------------------------------------- | -------------------------- |
| **Strict** (default) | The keyword is all you have typed since the last space or symbol | `eml` yes, `xeml` no       |
| **Loose**            | Your typing ends with the keyword, even inside a longer word     | `eml` yes, `xeml` also yes |

- A keyword needs at least two characters and no spaces. Use only **letters and digits**: MuttonText does not recognise other characters, so `;sig` never expands. The combo editor warns you about such keywords.
- Avoid the beginnings of real words. The keyword `sig` would also expand while you type `signature`.
- Two enabled combos cannot share a keyword. A duplicated combo therefore starts disabled.
- To turn one combo off, right-click it and choose **Disable**. To pause them all, untick **Enable snippet expansion** in Preferences → Behavior.

### Groups

A combo expands only if both the combo **and its group** are enabled. Right-click a group in the sidebar to edit, disable or delete it. Disabling a group does not change the switches of its combos, so they work as before once you enable it again. If you delete a group, its combos move to the default group, switched off if the group was disabled.

### Paste methods

If a snippet does not arrive correctly in some app, try another method in Preferences → Advanced.

| Option in the app                     | On Linux                                                   | On macOS                                              |
| ------------------------------------- | ---------------------------------------------------------- | ----------------------------------------------------- |
| **Clipboard**                         | **Default.** Pastes, then restores your clipboard text     | Pastes, then restores your clipboard text             |
| **Simulate keystrokes**               | Types the snippet with `xdotool type`; useful in terminals | **Default.** Types the snippet character by character |
| **AppleScript paste (System Events)** | The same as **Simulate keystrokes**                        | Pastes, and leaves the snippet on your clipboard      |

### Excluded applications

On Linux with X11, combos do not expand in the apps you list under Preferences → Advanced. The list starts empty, so add your password manager yourself.

An entry matches any app whose window class contains it, ignoring case. To find the class, run `xprop WM_CLASS`, click the window, and use the second value.

> [!WARNING]
> Do not rely on this list to protect passwords. MuttonText needs `xdotool` and `/usr/bin/xprop` to find out which app is active, and **if it cannot, it expands anyway**. <!-- next-release --> `xprop` is in `x11-utils` on Debian and Ubuntu, and in `xprop` on Fedora. On macOS the list has no effect.

### Import and export

Both are in the **File** menu.

**Import** reads Beeftext JSON, Beeftext CSV, TextExpander CSV and MuttonText JSON files up to 10 MB, and detects the format for you. Entries that are not valid are skipped and listed. If a keyword already exists in your library, you choose what happens:

| Option                 | Result                                                                      |
| ---------------------- | --------------------------------------------------------------------------- |
| **Skip duplicates**    | Your combo stays, and the imported one is left out                          |
| **Overwrite existing** | The imported combo replaces yours                                           |
| **Rename imported**    | Both stay, and the imported keyword gets a number: `mysig` becomes `mysig2` |

After a rename, `mysig2` cannot expand while `mysig` is enabled, because `mysig` expands before you can type the `2`. Give one of them a different keyword, or disable one.

**Export** writes MuttonText JSON (all combos and groups), TextExpander CSV (keyword, snippet and name) or Cheatsheet CSV (group, keyword, name and description, without the snippets).

### Backups and recovery

A backup contains your combos, groups and preferences. Open **File → Backups…** to create, restore or delete one. Restoring a backup replaces your current library and preferences, but MuttonText backs them up first, so you can go back.

**Automatic backups** are on by default. MuttonText makes one at startup or after a change if the last backup is at least 24 hours old, and keeps the 10 newest backups. You can change both numbers, or turn automatic backups off, in Preferences → Data.

**If a data file is damaged,** MuttonText still starts. It keeps the damaged file as `<name>.corrupt-<time>`, restores your library from the newest usable backup, and explains what happened in a yellow banner. Damaged preferences are reset to the defaults, including the list of excluded applications.

### Variables

> [!NOTE]
> **Coming in the next release.** The current version inserts `#{...}` exactly as you wrote it, although the combo editor already has an **Insert Variable** menu. This section describes what the next release will do. <!-- next-release -->

| Variable                           | Inserts                                                           | Example               |
| ---------------------------------- | ----------------------------------------------------------------- | --------------------- |
| `#{date}`                          | Today's date                                                      | `2026-03-14`          |
| `#{time}`                          | The current time                                                  | `09:26:53`            |
| `#{dateTime}`                      | Date and time                                                     | `2026-03-14 09:26:53` |
| `#{dateTime:%d.%m.%Y %H:%M}`       | Date or time in your own format                                   | `14.03.2026 09:26`    |
| `#{dateTime:+1d}`                  | Date and time, shifted                                            | `2026-03-15 09:26:53` |
| `#{dateTime:+1d:%Y-%m-%d}`         | Shifted, in your own format                                       | `2026-03-15`          |
| `#{clipboard}`                     | The text on your clipboard                                        |                       |
| `#{combo:mysig}`                   | The snippet of the combo `mysig`                                  |                       |
| `#{upper:mysig}`, `#{lower:mysig}` | The same, in upper or lower case                                  |                       |
| `#{cursor}`                        | Nothing; the text cursor is placed here after the snippet arrives |                       |
| `#{envVar:USER}`                   | An environment variable                                           | `alex`                |

- **Formats** use [strftime codes](https://docs.rs/chrono/latest/chrono/format/strftime/index.html) and may contain colons.
- **Shifts** are a sign, a number and a unit: `s`, `m` (minutes), `h`, `d`, `w`, `M` (months) or `y`. For example, `-2h` or `+1w`.
- **Environment variables** are limited to `HOME`, `USER`, `USERNAME`, `LANG`, `SHELL`, `TERM`, `PATH`, `COMPUTERNAME`, `HOSTNAME`, `OS`, `PROCESSOR_ARCHITECTURE`, `TMP`, `TEMP` and `TMPDIR`.
- **To insert a variable's text itself,** put a backslash in front: `\#{date}` inserts `#{date}`. Anything MuttonText does not understand, such as `#{foo}`, stays as it is.

### Shortcuts

| In the MuttonText window                                    | Action                                         |
| ----------------------------------------------------------- | ---------------------------------------------- |
| <kbd>Ctrl</kbd>+<kbd>,</kbd> or <kbd>Cmd</kbd>+<kbd>,</kbd> | Open Preferences                               |
| <kbd>Esc</kbd>                                              | Close the combo or group editor without saving |
| Double-click a combo                                        | Edit it                                        |
| Right-click a combo                                         | Edit, duplicate, enable or disable, delete     |

### Data folder

- Linux: `~/.config/muttontext/`, or `$XDG_CONFIG_HOME/muttontext/` if you have set that variable
- macOS: `~/Library/Application Support/muttontext/`

It holds `combos.json`, `preferences.json` and a `backups` folder, plus copies of files that were damaged (`.corrupt-<time>`) or converted from an older version (`.v1.bak`). The optional [AutoKey integration](#integrations) also keeps its API key file in `~/.config/muttontext/`.

## How it works

MuttonText keeps only the word you are typing in memory, up to 256 characters. Backspace removes one character from it, and a space, symbol or navigation key clears it.

```mermaid
flowchart TD
    press["Key press"] --> hook["Keyboard hook<br/>Linux: rdev<br/>macOS: IOHID"]
    hook --> letter{{"Letter or digit?"}}
    letter -- "No" --> clear["Clear the buffer"]
    letter -- "Yes" --> buffer["Add it to the buffer"]
    buffer --> found{{"Keyword match,<br/>app not excluded?"}}
    found -- "Yes" --> erase["Erase the keyword<br/>with Backspace"]
    found -- "No" --> next["Wait for<br/>the next key"]
    clear --> next
    erase --> method{{"Paste method?"}}
    method -- "Clipboard" --> paste["Paste, then restore<br/>clipboard text"]
    method -- "Keystrokes" --> typed["Type the snippet"]
```

The window is a React app. It talks to a Rust backend, which owns the data and does the typing.

```mermaid
flowchart TB
    subgraph frontend ["Frontend"]
        ui["React components"] --> stores["Zustand stores"]
        stores --> wrapper["IPC wrapper<br/>lib/tauri.ts"]
        ui --> wrapper
    end
    subgraph backend [" "]
        commands["Rust backend<br/>Tauri commands"] --> library["Combo manager"]
        commands --> prefs["Preferences manager"]
        commands --> backups["Backup, import,<br/>export managers"]
        commands --> engine["Expansion engine"]
    end
    wrapper <--> commands
    library --> combosfile[("combos.json")]
    prefs --> prefsfile[("preferences.json")]
    backups --> backupfiles[("backups folder")]
    engine <--> os["Keyboard,<br/>clipboard,<br/>active window"]
```

## Platform support

| Platform                 | Install                     | Key capture                    | Excluded applications          |
| ------------------------ | --------------------------- | ------------------------------ | ------------------------------ |
| Linux, X11 (x86_64)      | ✅ `.deb`, `.rpm`, AppImage | ✅ Yes                         | ✅ Yes                         |
| Linux, Wayland (x86_64)  | ✅ Same packages            | ⚠️ Only in apps using XWayland | ⚠️ Only in apps using XWayland |
| macOS 12+, Apple Silicon | ✅ `.dmg`                   | ✅ With both permissions       | ❌ No effect                   |
| macOS, Intel             | ❌ No build                 | Not tested                     | ❌ No effect                   |
| Windows                  | ❌ No build                 | ❌ No                          | ❌ No                          |

## Known limitations

- **The window must stay open.** There is no background mode, so closing the window quits the app.
- **Keywords follow the US QWERTY layout.** MuttonText reads the position of letter and digit keys and ignores Shift. On other layouts a key can count as a different letter, and a case-sensitive keyword works only if it is all lower case.
- **Linux needs `xdotool` and X11.** Without `xdotool`, nothing expands. Apps running natively on Wayland are not covered.
- **Expansion is not instant.** There are fixed pauses around erasing and pasting, and a keyword typed right after an expansion can be missed.
- **Mouse clicks do not clear the current word.** If a keyword does not expand after you click somewhere else, press space and type it again.

Fixes for these are coming in the next release:

- **Only clipboard text is restored.** If you copied an image or a file, the Clipboard paste method loses it. <!-- next-release -->
- **On Linux, shortcuts count as typing.** Letters you press together with Ctrl, Alt or Super are added to the current word, so a strict keyword typed right after a shortcut may not expand. Press space first. <!-- next-release -->
- **Run one copy at a time.** Nothing stops a second copy from starting, and two copies both expand your keywords. <!-- next-release -->

## Not yet available

This is a list of gaps, not a schedule:

- System tray icon and running in the background
- Combo picker window and global shortcuts
- Keywords with punctuation, and keyboard layouts other than US QWERTY
- Variables for input, keys, shortcuts, delays and shell commands
- Update checks at startup, and signed automatic updates
- Excluded applications on macOS
- Key capture in native Wayland apps
- Intel Mac builds and Windows support

Some controls in Preferences are saved but do nothing yet: the default matching mode and case sensitivity, the expansion sound, the system tray, starting minimized, the picker and trigger shortcuts, and automatic update checks.

## Troubleshooting

<details>
<summary><b>Nothing expands</b></summary>

- **Everywhere:** check that MuttonText is open, that **Enable snippet expansion** is on in Preferences → Behavior, that the combo and its group are enabled, and that the keyword has only letters and digits.
- **Linux:** run `echo $XDG_SESSION_TYPE`. If it prints `wayland`, log in to an X11 session if your desktop offers one. Then run `command -v xdotool`; if it prints nothing, install `xdotool`.
- **macOS:** check that MuttonText is on under **both** Accessibility and Input Monitoring in System Settings → Privacy & Security, then quit and reopen the app.

</details>

<details>
<summary><b>The keyword disappears, but the snippet is wrong or missing</b></summary>

Change the [paste method](#paste-methods). In Linux terminals, choose **Simulate keystrokes**.

</details>

<details>
<summary><b>Get a log for a bug report</b></summary>

MuttonText logs to the terminal, not to a file. On Linux, quit the app, run `muttontext` in a terminal and repeat the problem. The log includes your keywords and the length of each snippet, but not the snippet text.

Do not set `RUST_LOG=debug` on macOS: at that level the log contains every key you press, passwords included.

</details>

## Build from source

You need [Node.js](https://nodejs.org/) 20.19+ or 22.12+, [Rust](https://rustup.rs/) 1.85+, and the system packages for your platform.

<details>
<summary><b>System packages</b></summary>

**Debian and Ubuntu** (the list CI uses, plus the compiler):

```bash
sudo apt install build-essential libwebkit2gtk-4.1-dev libgtk-3-dev \
  libayatana-appindicator3-dev librsvg2-dev libxdo-dev libx11-dev \
  libxcb1-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
  libasound2-dev xdotool xvfb xauth dpkg-dev
```

**Fedora** (not covered by CI):

```bash
sudo dnf install webkit2gtk4.1-devel gtk3-devel libappindicator-gtk3-devel \
  librsvg2-devel libxdo-devel libX11-devel libXtst-devel libxcb-devel \
  alsa-lib-devel openssl-devel xdotool
sudo dnf group install c-development
```

**macOS:** `xcode-select --install`

</details>

```bash
git clone https://github.com/Muminur/MuttonText.git
cd MuttonText
npm ci
npm run tauri dev      # run the app in development mode
npm run tauri build    # build packages into src-tauri/target/release/bundle/
```

Before you open a pull request, run the same checks as CI. The script needs bash; on Windows, run it from Git Bash.

```bash
npm run ci:local                       # everything
npm run ci:local -- --frontend-only    # or --rust-only
```

[CONTRIBUTING.md](CONTRIBUTING.md) lists the single commands and explains how pull requests and releases work.

The Rust code also compiles on Windows, for development and testing only. It captures no keys there.

<details>
<summary><b>Project structure</b></summary>

```text
MuttonText/
├── src/                     React frontend
│   ├── components/          combo, group, preferences, data and common UI
│   ├── stores/              Zustand stores
│   ├── hooks/               React hooks
│   └── lib/                 IPC wrapper, types and validation schemas
├── src-tauri/               Rust backend
│   ├── src/commands/        Tauri commands called by the frontend
│   ├── src/managers/        combos, matching, substitution, import, backups
│   ├── src/models/          data types
│   ├── src/platform/        keyboard hooks for Linux and macOS
│   ├── src/startup.rs       loading and recovery of the data files
│   └── tauri.conf.json      app and package settings
├── docs/assets/             images for this README
├── integrations/            optional AutoKey scripts
├── scripts/                 offline CI, development and packaging scripts
├── tests/                   package installation tests
└── .github/workflows/       checks, CI and releases
```

</details>

## Integrations

**Claude with AutoKey (experimental, Linux only).** A separate set of [AutoKey](https://github.com/autokey/autokey) scripts, meant to rewrite selected text with Claude, for example turning notes into an email. It is not part of the MuttonText app, has not been tested with a current AutoKey version, and is not expected to work without manual changes. It needs your own Anthropic API key and **sends the text you select to the Anthropic API**. See its [README](integrations/claude-autokey/README.md).

## Contributing

Bug reports and pull requests are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) first, and use the [issue tracker](https://github.com/Muminur/MuttonText/issues) for bugs and ideas. For a bug, include your system, session type (X11 or Wayland), MuttonText version and [log](#troubleshooting). Report security problems privately, as described in [SECURITY.md](SECURITY.md). Changes are listed in [CHANGELOG.md](CHANGELOG.md) and the [release notes](https://github.com/Muminur/MuttonText/releases).

## License

MuttonText is released under the [MIT License](LICENSE). It was inspired by [Beeftext](https://github.com/xmichelo/Beeftext) and is built with [Tauri](https://tauri.app/). Thanks to everyone who has [contributed](https://github.com/Muminur/MuttonText/graphs/contributors).
