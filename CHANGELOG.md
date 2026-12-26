# Changelog

This file lists the changes that matter to users and contributors. The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and version numbers follow [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The entries up to 0.6.3 were written in December 2026 from the source code of each release. Before that, this file had one entry, and it listed features that did not work.

## [Unreleased]

The window works at every size, down to the smallest one, and in both themes.

### Changed

- The list of combos hides columns when there is not enough room: first **Last Used**, then **Group**, then **Snippet**. Texts that are cut off are shown in full when you point at them. While **Last Used** is hidden, a button next to **Name** opens a menu to sort by it.
- The sidebar takes at most 40 % of the window.
- In the combo editor, only the fields scroll. The title and the **Save** button always stay in view.

### Added

- End-to-end tests of the window in a browser, with Playwright. They run for every pull request.
- Screenshots in the README.

### Fixed

- The list of combos could not be read in the default window size, and could not be used in the smallest one.
- The top of the **Insert Variable** menu was cut off, and the menu was white in the dark theme.
- After you insert a variable, you can type on: the cursor is right behind it in the snippet. <kbd>Ctrl</kbd>+<kbd>Z</kbd> or <kbd>Cmd</kbd>+<kbd>Z</kbd> takes the variable out again.
- Export, Import, Preferences, Backups and the group editor fit into the smallest window, even with long file names, error messages or release notes. Before, some buttons were out of reach.
- A long message at the top of the window pushed the list out of view.
- Changing the width of the sidebar selected text in the window.
- Arabic, Hebrew and other texts from right to left lost their beginning in the list instead of their end.
- Dark theme: names of excluded applications and the close button of the combo editor were black, and drop-down lists, checkboxes and scrollbars were light.

### Security

- The app window can only open the release pages and downloads of MuttonText in your browser. Before, it could open any web, mail or phone link, and show files in the file manager.
- The content security policy of the app window now names the connection to the Rust part of the app. Without that, the app can fall back to a slower connection. Everything else is as strict as before, and a test makes sure that nothing is added by accident.

## [0.7.1] - 2026-12-26

Every control in the window now does what it says, and you can use the lists with the keyboard.

### Changed

- **Exports go to your downloads folder,** and the dialog shows where the file is. An existing file is never overwritten.
- Settings that have no effect yet are marked **Not available yet**: the system tray, starting minimized, both shortcuts, and automatic update checks.
- The paste methods have clearer names, such as **Paste from the clipboard** and **Type the text**. The third one, which did the same as one of the others, is only shown if you had chosen it.
- Deleting a group asks first, like deleting a combo or a backup.

### Added

- Keyboard operation of the lists of combos and groups: arrow keys, <kbd>Home</kbd>, <kbd>End</kbd>, <kbd>Enter</kbd>, <kbd>Space</kbd>, <kbd>Delete</kbd> and <kbd>Shift</kbd>+<kbd>F10</kbd>.
- **Move to Group** in the menu of a combo.

### Fixed

- The description of a new combo was not saved, and neither was the choice to create it disabled.
- The default matching mode, the default case sensitivity and the sound on expansion had no effect.
- The order of the groups and **Skip This Version** were forgotten.
- **Exit** did nothing, and files could not be dropped on the import dialog.
- Dialogs keep the keyboard focus, close with <kbd>Esc</kbd> and return to where you were.

### Removed

- The **Edit** menu and the button to switch the view. Neither did anything.

### Security

- The keys you type and your keywords no longer get into the log. Before, `RUST_LOG=debug` on macOS logged every key.

## [0.7.0] - 2026-12-26

Variables work, and expansion no longer gets in the way of your typing or your clipboard.

### Changed

- **`#{...}` in a snippet is filled in now.** Before, it was inserted as you wrote it. If you want the text itself, put a backslash in front: `\#{date}` inserts `#{date}`. Anything that is not a variable, such as `#{foo}`, stays as it is.
- **Typing on cancels an expansion.** If you press another key before the keyword is erased, nothing is replaced. Before, the wrong characters could be deleted.
- **The longest keyword wins** if what you typed matches several combos. Before, it was a matter of chance.
- **With excluded applications, nothing expands when the active one cannot be determined.** Before, everything expanded then. This needs `xprop`, which the `.deb` and `.rpm` packages now install.
- Only one copy of MuttonText runs at a time. A second one quits with a message in the terminal.
- **AppleScript paste** on macOS puts back what you had copied, like the other way of pasting.

### Added

- Variables for the date and time, the clipboard, other combos, the cursor position and some environment variables. See [Variables](README.md#variables).
- A banner when the keyboard cannot be read or the active application is unknown.
- The **Last Used** column and the number of uses are filled in.

### Fixed

- Pasting lost what you had copied, unless it was plain text. Files, images and text with its HTML formatting are now put back. If you copy something else in the meantime, that is left alone.
- On Linux, letters pressed together with Ctrl, Alt or Super counted as typing.
- On Linux, a mouse click now clears the current word.
- For half a second after an expansion, everything you typed was ignored.
- Expansion could stop working until a restart if `xdotool` did not answer.

### Removed

- Variables in the **Insert Variable** menu that do not exist.

## [0.6.6] - 2026-12-26

Documentation only: a new README, this changelog, a contributing guide, a security policy, and forms for bug reports and feature requests.

## [0.6.5] - 2026-12-26

Import, backups and restore now work, and a damaged file no longer stops the app from starting.

### Changed

- **Groups have their own switch.** A combo expands only if both it and its group are enabled. Before, a combo that you enabled inside a disabled group still expanded; now it does not. Switching a group off and on no longer changes the switches of its combos.
- **`combos.json` has a new format (version 2).** Your file is converted the first time this version saves it, and the original is kept as `combos.json.v1.bak`. Combos in a disabled group are marked as enabled during the conversion, but stay off until you enable the group. This includes combos that you had disabled one by one.
- **Deleting `combos.json` by hand no longer gives you an empty library.** If backups exist, the newest one is restored at the next start.
- **Automatic backups really run.** The setting was already on by default but did nothing. MuttonText now keeps the 10 newest backups, manual ones included, unless you change the limit in Preferences → Data.
- Two enabled combos can no longer have the same keyword. A duplicated combo starts disabled.
- Keywords must have 2 to 128 characters and no spaces, however they are added.

### Added

- Recovery at startup: a damaged data file is kept as `<name>.corrupt-<time>`, the library is restored from the newest usable backup, and a banner explains what happened.
- Backups include preferences.
- A warning in the combo editor when a keyword contains characters that MuttonText cannot recognise. Only the letters a–z and digits work.
- `npm run ci:local`, which runs the frontend and Rust checks of the CI on your own computer.

### Fixed

- Import reported success but changed nothing. It now adds combos and groups to your library, and lists the entries it had to skip. "Skip", "Overwrite" and "Rename" work; renaming adds a number, such as `sig2`.
- Restoring a backup reported success but changed nothing. It now replaces your library and preferences, after backing up the current ones.
- CSV files with quotes, commas or line breaks in a snippet are read correctly, and so are backup files from Beeftext.
- The app did not start if `combos.json` or `preferences.json` was damaged.
- Some changes, such as disabling a group, took effect only after a restart or the next change to a combo.
- Dialogs show the actual error instead of a general message.

## [0.6.4] - 2026-12-24

This release changes how MuttonText is built and tested. The app itself works as in 0.6.3.

### Added

- Automatic checks for every pull request: lint, formatting, types, and frontend and Rust tests. The `.deb` package is built and installed on Ubuntu 22.04 and 24.04.
- The Rust code builds and runs its tests on Linux, macOS and Windows. On Windows it captures no keys.

### Changed

- A release is published only if all checks pass, and it is built from the exact commit that was tested.
- Building from source needs Rust 1.85 or later.

### Fixed

- The About dialog shows the real version.
- `latest.json` no longer lists a macOS Intel package that does not exist.

### Security

- Updated `zod`, the library that validates data in the app window, from version 3 to 4.
- Release workflows use pinned actions and only the permissions they need.

## [0.6.3] - 2026-03-13

### Fixed

- A new paste method applies at once, without a restart.
- On macOS, the **AppleScript paste** method no longer depends on System Events to paste.

## [0.6.2] - 2026-03-13

### Fixed

- **Cancel** in Preferences discards your changes; before, they were still there when you reopened the dialog.

## [0.6.1] - 2026-03-13

### Fixed

- The group editor has a description for screen readers.

## [0.6.0] - 2026-03-13

No changes: the source code is identical to 0.5.3.

## [0.5.3] - 2026-03-12

The same source code as 0.5.2, now with packages to download.

## [0.5.2] - 2026-03-12

This release has no packages. There is no version 0.5.1.

### Added

- An About dialog.
- A size limit of 10 MB for imported files.

### Fixed

- The paste methods on macOS.
- Menu items that did nothing.
- Dialogs that ignored the dark theme.
- **Cancel** in Preferences restores the previous theme.

### Security

- Updated `rollup` and `minimatch` because of published vulnerabilities.

## [0.5.0] - 2026-03-11

### Added

- A new way to read the keyboard on macOS. Before, MuttonText received no keys on macOS Ventura.
- A banner on macOS when the Accessibility permission is missing.

### Changed

- Expansion on macOS is faster, and typing the snippet is the default paste method there.

## [0.4.0] - 2026-03-09

Documentation only.

## [0.3.0] - 2026-03-02

### Added

- An installer, configuration files and a tutorial for the AutoKey scripts. They are experimental; see their [README](integrations/claude-autokey/README.md).

## [0.2.0] - 2026-03-02

### Added

- Experimental AutoKey scripts that send selected text to Claude. They are separate from the app.

## [0.1.0] - 2026-03-02

### Added

- Packages for macOS on Apple Silicon (`.dmg`) and an AppImage for Linux.
- **Start at login.**
- **Check for Updates** in Preferences asks GitHub for the latest release.

### Fixed

- On Linux, the old clipboard text was pasted instead of the snippet.
- The text cursor was invisible in the snippet editor, and labels were hard to read in the dark theme.

### Removed

- The macOS package for Intel processors.

## [0.0.1] - 2026-02-08

The first release, for Linux (`.deb`, `.rpm`) and macOS on Intel (`.dmg`).

### Added

- Create, edit, duplicate and delete combos, and put them into groups.
- Expansion with strict or loose matching.
- Export to MuttonText JSON, TextExpander CSV and Cheatsheet CSV.
- Create, list and delete backups of combos and groups.
- Preferences, with a light and a dark theme.

### Known issues

- Import and restore reported success but changed nothing. Automatic backups never ran.
- Variables such as `#{date}` were inserted as plain text.
- The source code also contained a combo picker, global shortcuts, a tray icon, a first-run guide, emoji codes, sounds and protection against a second running copy. The app did not use any of them.

[Unreleased]: https://github.com/Muminur/MuttonText/compare/v0.7.1...HEAD
[0.7.1]: https://github.com/Muminur/MuttonText/compare/v0.7.0...v0.7.1
[0.7.0]: https://github.com/Muminur/MuttonText/compare/v0.6.6...v0.7.0
[0.6.6]: https://github.com/Muminur/MuttonText/compare/v0.6.5...v0.6.6
[0.6.5]: https://github.com/Muminur/MuttonText/compare/v0.6.4...v0.6.5
[0.6.4]: https://github.com/Muminur/MuttonText/compare/v0.6.3...v0.6.4
[0.6.3]: https://github.com/Muminur/MuttonText/compare/v0.6.2...v0.6.3
[0.6.2]: https://github.com/Muminur/MuttonText/compare/v0.6.1...v0.6.2
[0.6.1]: https://github.com/Muminur/MuttonText/compare/v0.6.0...v0.6.1
[0.6.0]: https://github.com/Muminur/MuttonText/compare/v0.5.3...v0.6.0
[0.5.3]: https://github.com/Muminur/MuttonText/compare/v0.5.2...v0.5.3
[0.5.2]: https://github.com/Muminur/MuttonText/compare/v0.5.0...v0.5.2
[0.5.0]: https://github.com/Muminur/MuttonText/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/Muminur/MuttonText/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/Muminur/MuttonText/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/Muminur/MuttonText/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/Muminur/MuttonText/compare/v0.0.1...v0.1.0
[0.0.1]: https://github.com/Muminur/MuttonText/releases/tag/v0.0.1
