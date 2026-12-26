# Changelog

This file lists the changes that matter to users and contributors. The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and version numbers follow [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The entries up to 0.6.3 were written in December 2026 from the source code of each release. Before that, this file had one entry, and it listed features that did not work.

## [Unreleased]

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

[Unreleased]: https://github.com/Muminur/MuttonText/compare/v0.6.4...HEAD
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
