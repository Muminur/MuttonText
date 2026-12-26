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

<table>
  <tr>
    <td colspan="3" width="50%"><img src="docs/assets/screenshots/main-window.png" alt="The main window in the light theme: groups on the left, and a list of combos with their name, keyword, snippet and group"></td>
    <td colspan="3" width="50%"><img src="docs/assets/screenshots/main-window-dark.png" alt="The same window in the dark theme"></td>
  </tr>
  <tr>
    <td colspan="2" width="33%" valign="top"><img src="docs/assets/screenshots/combo-editor.png" alt="The combo editor with the Insert Variable menu open"><br><sub>Combo editor and variables</sub></td>
    <td colspan="2" width="33%" valign="top"><img src="docs/assets/screenshots/preferences.png" alt="The Advanced tab of the preferences, with the paste method and a list of two excluded applications"><br><sub>Paste method and excluded apps</sub></td>
    <td colspan="2" width="33%" valign="top"><img src="docs/assets/screenshots/backups.png" alt="The backup manager with four backups, their dates and sizes, and buttons to restore or delete each one"><br><sub>Backups</sub></td>
  </tr>
</table>

## Contents

- [Features](#features)
- [Quick start](#quick-start)
- [Installation](#installation)
- [Using MuttonText](#using-muttontext): [matching](#matching), [variables](#variables), [groups](#groups), [paste methods](#paste-methods), [excluded applications](#excluded-applications), [import and export](#import-and-export), [backups and recovery](#backups-and-recovery), [keyboard and mouse](#keyboard-and-mouse), [data folder](#data-folder)
- [How it works](#how-it-works)
- [Platform support](#platform-support), [known limitations](#known-limitations) and [what is not yet available](#not-yet-available)
- [Troubleshooting](#troubleshooting)
- [Build from source](#build-from-source)
- [Integrations](#integrations), [contributing](#contributing) and [license](#license)

## Features

<table>
  <tr>
    <td width="33%" valign="top"><b>⌨️ Keyword to snippet</b><br>The snippet appears as soon as you type the last character of its keyword. No trigger key is needed.</td>
    <td width="33%" valign="top"><b>🧩 Variables</b><br>Insert the date, the time, your clipboard text or another combo with <code>#{...}</code>, and choose where the cursor ends up.</td>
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
- If what you typed matches several combos, the longest keyword wins. With the loose keywords `ml` and `eml`, typing `eml` expands `eml`.
- If you type on before the keyword is erased, the expansion is cancelled and your text stays as it is. On Linux, a mouse click does the same.
- New combos start with the matching mode and case sensitivity you set in Preferences → Behavior.
- To turn one combo off, right-click it and choose **Disable**. To pause them all, untick **Enable snippet expansion** in Preferences → Behavior.

### Variables

Variables are filled in each time a combo expands. Type them into the snippet, or pick them from **Insert Variable** in the combo editor.

| Variable                           | Inserts                                                     | Example               |
| ---------------------------------- | ----------------------------------------------------------- | --------------------- |
| `#{date}`                          | Today's date                                                | `2026-03-14`          |
| `#{time}`                          | The current time                                            | `09:26:53`            |
| `#{dateTime}`                      | Date and time                                               | `2026-03-14 09:26:53` |
| `#{dateTime:%d.%m.%Y %H:%M}`       | Date or time in your own format                             | `14.03.2026 09:26`    |
| `#{dateTime:+1d}`                  | Date and time, shifted                                      | `2026-03-15 09:26:53` |
| `#{dateTime:+1d:%Y-%m-%d}`         | Shifted, in your own format                                 | `2026-03-15`          |
| `#{clipboard}`                     | The text on your clipboard, or nothing if it has no text    |                       |
| `#{combo:mysig}`                   | The snippet of the combo `mysig`, with its variables        |                       |
| `#{upper:mysig}`, `#{lower:mysig}` | The same, in upper or lower case                            |                       |
| `#{cursor}`                        | Nothing; the text cursor is placed here after the expansion |                       |
| `#{envVar:USER}`                   | An environment variable                                     | `alex`                |

- **Names** are case-sensitive: `#{dateTime}` works, `#{datetime}` does not.
- **Formats** use [strftime codes](https://docs.rs/chrono/latest/chrono/format/strftime/index.html) and may contain colons.
- **Shifts** are a sign, a number and a unit: `s`, `m` (minutes), `h`, `d`, `w`, `M` (months) or `y`. For example, `-2h` or `+1w`.
- **Other combos** are only inserted if they and their groups are enabled, up to 10 levels deep.
- **The cursor** is moved with the <kbd>←</kbd> key. It stays at the end of the snippet if that would take more than 1,000 steps, or if the snippet has right-to-left text such as Arabic or Hebrew. Only the first `#{cursor}` counts.
- **Environment variables** are limited to `HOME`, `USER`, `USERNAME`, `LANG`, `SHELL`, `TERM`, `PATH`, `COMPUTERNAME`, `HOSTNAME`, `OS`, `PROCESSOR_ARCHITECTURE`, `TMP`, `TEMP` and `TMPDIR`.
- **To insert a variable's text itself,** put a backslash in front: `\#{date}` inserts `#{date}`. Anything MuttonText does not understand, such as `#{foo}`, stays as it is.
- **Very large snippets:** with more than 1,000 variables or 1,000,000 bytes of text, the snippet is inserted without filling in anything.

### Groups

A combo expands only if both the combo **and its group** are enabled. Right-click a group in the sidebar to edit, disable or delete it. Disabling a group does not change the switches of its combos, so they work as before once you enable it again. If you delete a group, its combos move to the default group, switched off if the group was disabled.

### Paste methods

If a snippet does not arrive correctly in some app, try the other method in Preferences → Advanced.

| System | Option in the app                     | What it does                                                        |
| ------ | ------------------------------------- | ------------------------------------------------------------------- |
| Linux  | **Paste from the clipboard (Ctrl+V)** | **Default.** Pastes the snippet, then puts back what you had copied |
| Linux  | **Type the text (xdotool)**           | Types the snippet character by character; useful in terminals       |
| macOS  | **Type the text (key presses)**       | **Default.** Types the snippet and leaves the clipboard alone       |
| macOS  | **Paste from the clipboard (Cmd+V)**  | Pastes the snippet, then puts back what you had copied              |

- **Typing:** a line break can act like the <kbd>Enter</kbd> key, which sends the message in many chat apps.
- **Pasting:** text with its HTML formatting, images and copied files are put back afterwards. Other formats, such as RTF, are lost.
- **If MuttonText cannot read what you had copied,** it types a short snippet instead of pasting it. A snippet with more than 1,000 characters or with line breaks or tabs is still pasted, and what you had copied is lost.

If you once chose **xdotool** or **AppleScript** in an older version, that option stays in the list until you choose another one. On Linux it types the snippet, on macOS it pastes.

### Excluded applications

On Linux with X11, combos do not expand in the apps you list under Preferences → Advanced. The list starts empty, so add your password manager yourself. Nothing ever expands in MuttonText's own window.

An entry matches any app whose window class contains it, ignoring case. To find the class, run `xprop WM_CLASS`, click the window, and use the second value.

MuttonText uses `xdotool` and `xprop` to find out which app is active. As long as there is an entry in the list and the active app cannot be determined, **nothing expands**, and a yellow banner tells you why. The `.deb` and `.rpm` packages install both programs. With the AppImage, install `xprop` yourself: it is in `x11-utils` on Debian and Ubuntu, and in `xprop` on Fedora.

> [!WARNING]
> **On macOS the list has no effect:** combos expand in every app. On Linux it only stops expansions. MuttonText still reads the keys you press in an excluded app, so do not rely on the list to protect passwords.

### Import and export

Both are in the **File** menu.

**Import** reads Beeftext JSON, Beeftext CSV, TextExpander CSV and MuttonText JSON files up to 10 MB, and detects the format for you. Entries that are not valid are skipped and listed. If a keyword already exists in your library, you choose what happens:

| Option                 | Result                                                                      |
| ---------------------- | --------------------------------------------------------------------------- |
| **Skip duplicates**    | Your combo stays, and the imported one is left out                          |
| **Overwrite existing** | The imported combo replaces yours                                           |
| **Rename imported**    | Both stay, and the imported keyword gets a number: `mysig` becomes `mysig2` |

After a rename, `mysig2` cannot expand while `mysig` is enabled, because `mysig` expands before you can type the `2`. Give one of them a different keyword, or disable one.

**Export** writes MuttonText JSON (all combos and groups), TextExpander CSV (keyword, snippet and name) or Cheatsheet CSV (group, keyword, name and description, without the snippets). The file goes to your downloads folder, or to your home folder if you have none, and the dialog shows where it is. An existing file is never overwritten: the next export is called `muttontext-export-2`, and so on.

### Backups and recovery

A backup contains your combos, groups and preferences. Open **File → Backups…** to create, restore or delete one. Restoring a backup replaces your current library and preferences, but MuttonText backs them up first, so you can go back.

**Automatic backups** are on by default. MuttonText makes one at startup or after a change if the last backup is at least 24 hours old, and keeps the 10 newest backups. You can change both numbers, or turn automatic backups off, in Preferences → Data.

**If a data file is damaged,** MuttonText still starts. It keeps the original as `<name>.corrupt-<time>` and explains in a yellow banner what happened. If only some entries are damaged, the others are kept. If the library cannot be read at all, it is restored from the newest usable backup. If the preferences cannot be read at all, they are reset to the defaults, and the list of excluded applications is empty.

### Keyboard and mouse

In the list of combos or groups:

| Key or click                                             | Action                                                                   |
| -------------------------------------------------------- | ------------------------------------------------------------------------ |
| <kbd>↑</kbd> <kbd>↓</kbd> <kbd>Home</kbd> <kbd>End</kbd> | Move through the list                                                    |
| <kbd>Enter</kbd> or double-click                         | Edit                                                                     |
| <kbd>Space</kbd>                                         | Select the combo, or show only the combos of the group                   |
| <kbd>Delete</kbd> or <kbd>Backspace</kbd>                | Delete, after a question                                                 |
| <kbd>Shift</kbd>+<kbd>F10</kbd>, menu key or right-click | Open the menu: edit, duplicate, move to group, enable or disable, delete |

Everywhere in the window, <kbd>Ctrl</kbd>+<kbd>,</kbd> or <kbd>Cmd</kbd>+<kbd>,</kbd> opens Preferences. <kbd>Esc</kbd> closes a dialog without saving.

### Data folder

- Linux: `~/.config/muttontext/`, or `$XDG_CONFIG_HOME/muttontext/` if you have set that variable
- macOS: `~/Library/Application Support/muttontext/`

It holds `combos.json`, `preferences.json` and a `backups` folder, plus copies of files that were damaged (`.corrupt-<time>`) or converted from an older version (`.v1.bak`). Only one copy of MuttonText runs at a time: a second one prints a message in the terminal and quits. The optional [AutoKey integration](#integrations) also keeps its API key file in `~/.config/muttontext/`.

## How it works

MuttonText keeps only the word you are typing in memory, up to 256 characters. Backspace removes one character from it. A space, a symbol, a navigation key or a shortcut such as <kbd>Ctrl</kbd>+<kbd>C</kbd> clears it, and on Linux so does a mouse click.

```mermaid
flowchart TD
    press["Key press"] --> hook["Keyboard hook<br/>Linux: rdev<br/>macOS: IOHID"]
    hook --> letter{{"Letter or digit?"}}
    letter -- "No" --> clear["Clear the buffer"]
    letter -- "Yes" --> buffer["Add it to the buffer"]
    buffer --> found{{"Keyword match,<br/>app not excluded?"}}
    found -- "Yes" --> vars["Fill in variables"]
    found -- "No" --> next["Wait for<br/>the next key"]
    clear --> next
    vars --> erase["Erase the keyword<br/>with Backspace"]
    erase --> method{{"Paste method?"}}
    method -- "Paste" --> paste["Paste, then restore<br/>the clipboard"]
    method -- "Type" --> typed["Type the snippet"]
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
- **Expansion is not instant.** There are fixed pauses around erasing and pasting. A keyword that you start to type before the last expansion has finished can be missed.
- **Pasting does not preserve everything.** Of what you had copied, only text, HTML, images and files are put back. See [paste methods](#paste-methods).
- **On macOS, mouse clicks do not clear the current word.** If a keyword does not expand after you click somewhere else, press space and type it again.
- **On macOS, apps cannot be excluded.** Combos expand everywhere, including in password managers.

## Not yet available

This is a list of gaps, not a schedule:

- System tray icon and running in the background
- Combo picker window and global shortcuts
- Keywords with punctuation, and keyboard layouts other than US QWERTY
- Variables for input, keys, shortcuts, delays and shell commands
- Automatic update checks, and a signed updater that installs new versions
- Excluded applications on macOS, and mouse clicks that clear the current word there
- Key capture in native Wayland apps
- Intel Mac builds and Windows support
- Choosing where an export is saved

Preferences marks the settings that have no effect yet with **Not available yet**: the system tray, starting minimized, both shortcuts, and automatic update checks.

## Troubleshooting

<details>
<summary><b>Nothing expands</b></summary>

- **Everywhere:** check that MuttonText is open, that **Enable snippet expansion** is on in Preferences → Behavior, that the combo and its group are enabled, and that the keyword has only letters and digits. If there is a yellow banner, it says what is wrong.
- **Linux:** run `echo $XDG_SESSION_TYPE`. If it prints `wayland`, log in to an X11 session if your desktop offers one. Then run `command -v xdotool`; if it prints nothing, install `xdotool`. If you have [excluded applications](#excluded-applications), check `command -v xprop` too.
- **macOS:** check that MuttonText is on under **both** Accessibility and Input Monitoring in System Settings → Privacy & Security, then quit and reopen the app.

</details>

<details>
<summary><b>The keyword disappears, but the snippet is wrong or missing</b></summary>

Change the [paste method](#paste-methods). In Linux terminals, choose **Type the text (xdotool)**.

</details>

<details>
<summary><b>Get a log for a bug report</b></summary>

MuttonText logs to the terminal, not to a file. On Linux, quit the app, run `muttontext` in a terminal and repeat the problem. For more detail, start it with `RUST_LOG=debug muttontext`.

The log never contains the keys you type or the text of your snippets. It can contain file paths, the names of your excluded applications and, if your library is damaged, the keywords of the damaged combos. Read it before you post it.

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
npm run ci:local                       # everything except the end-to-end tests
npm run ci:local -- --frontend-only    # or --rust-only
```

The end-to-end tests run the real window content in Chromium, with a stand-in for the Rust backend. They also make the screenshots on this page.

```bash
npx playwright install chromium        # once
npm run test:e2e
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
├── e2e/                     end-to-end tests in a browser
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
