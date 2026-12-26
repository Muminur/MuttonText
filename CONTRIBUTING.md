# Contributing to MuttonText

Thank you for helping. This page covers reporting bugs, suggesting features, setting up the project, testing, and getting a pull request merged.

## Report a bug

1. Check the [open issues](https://github.com/Muminur/MuttonText/issues) and the [known limitations](README.md#known-limitations).
2. Check that the bug still exists in the [latest release](https://github.com/Muminur/MuttonText/releases/latest).
3. Open a [bug report](https://github.com/Muminur/MuttonText/issues/new?template=bug_report.yml). The form asks for your system, session type (X11 or Wayland), version and steps.

MuttonText logs to the terminal and does not write log files. To get a log on Linux, quit the app, run `muttontext` in a terminal and repeat the problem. For more detail, start it with `RUST_LOG=debug muttontext`. The log never contains typed keys or snippet text, but it can contain file paths and the names of excluded applications, so read it before you post it.

Do not report security problems in a public issue. See [SECURITY.md](SECURITY.md).

## Suggest a feature

Check the [existing requests](https://github.com/Muminur/MuttonText/issues?q=is%3Aissue+label%3Aenhancement) and the list of [features that are not yet available](README.md#not-yet-available). Then open a [feature request](https://github.com/Muminur/MuttonText/issues/new?template=feature_request.yml) and describe the problem you want to solve. MuttonText keeps all data on the user's computer, so features that need an account or a server are unlikely to be accepted.

## Set up the project

| You need        | Version                                                                      |
| --------------- | ---------------------------------------------------------------------------- |
| Node.js         | 20.19 or later, or 22.12 or later. CI uses Node 20                           |
| Rust            | 1.85 or later (`rust-version` in `src-tauri/Cargo.toml`). CI uses the latest |
| bash            | For the scripts. On Windows, use Git Bash                                    |
| System packages | On Linux, see [System packages](README.md#build-from-source) in the README   |

On macOS, install the Xcode command line tools with `xcode-select --install`.

```bash
git clone https://github.com/Muminur/MuttonText.git
cd MuttonText
npm ci
npm run tauri dev
```

You can also build and test on Windows, but the app captures no keys there.

## Run the checks

Run the offline CI before you push. It runs the same lint, formatting, type and test steps as the `Checks` jobs on GitHub:

```bash
npm run ci:local
```

Pass options after `--`, for example `npm run ci:local -- --frontend-only`:

| Option            | Effect                                                                  |
| ----------------- | ----------------------------------------------------------------------- |
| `--frontend-only` | Skip the Rust checks                                                    |
| `--rust-only`     | Skip the frontend checks                                                |
| `--e2e`           | Also run the [end-to-end tests](#end-to-end-tests). They need a browser |
| `--no-install`    | Skip `npm ci` and use the installed packages                            |
| `--offline`       | Use only cached packages, and skip `npm audit`                          |

Without `--e2e`, it does not run the end-to-end tests, which GitHub also runs. It does not build packages and does not run the macOS checks. To run it on every `git push`, create an executable file `.git/hooks/pre-push`:

```sh
#!/bin/sh
exec bash scripts/pre-push.sh
```

### Single commands

Run these in the project root:

| Task                                       | Command                              |
| ------------------------------------------ | ------------------------------------ |
| Types, lint, formatting and frontend tests | `npm run test:all`                   |
| Frontend tests only                        | `npm test`, or `npm run test:watch`  |
| Frontend test coverage                     | `npm run test:coverage`              |
| End-to-end tests                           | `npm run test:e2e`                   |
| Fix lint and formatting                    | `npm run lint:fix`, `npm run format` |

Run these in `src-tauri/`, which holds the only `Cargo.toml`:

| Task           | Command                                                    |
| -------------- | ---------------------------------------------------------- |
| Formatting     | `cargo fmt`, or `cargo fmt --check`                        |
| Lint           | `cargo clippy --all-targets -- -D warnings`                |
| Tests on Linux | `RUST_TEST_THREADS=1 xvfb-run -a cargo test --lib --tests` |
| Tests on macOS | `cargo test --lib`                                         |

The Rust commands need a `dist` folder in the project root. Run `npm run build` once to create it; the offline CI does this for you.

## Write tests first

We work test-first: write a test that fails, make it pass with the smallest change, then clean up. A pull request that changes behaviour needs a test that fails without the change.

- Frontend tests use Vitest and live in a `__tests__` folder next to the code.
- Rust unit tests live in a `tests` module at the end of the file they test.
- Rust tests that write files use a temporary folder (`tempfile`), never the real data folder.

### End-to-end tests

The Playwright tests in `e2e/specs/` run the real frontend in Chromium. Playwright cannot drive a Tauri window, so `e2e/support/fakeBackend.ts` takes the place of the Rust backend. Install the browser once, then run the tests:

```bash
npx playwright install chromium    # on Linux, add --with-deps for the system libraries
npm run test:e2e
```

- **Every backend call goes to the fake backend.** Never call a real one from an end-to-end test. What a test does not cover this way is the Rust code, the keyboard and the system webview.
- **An unknown command fails the test.** If you add or change a command, add it to `fakeBackend.ts` too. A console error or a request to another server also fails the test.
- **Port 1420:** on your computer, the tests use whatever already runs there. Stop the development server of another checkout first.
- **Layout:** `visual-smoke.spec.ts` opens every dialog and menu in three window sizes and both themes. Add yours there.
- **Screenshots:** if you change how the window looks, run `npm run test:e2e:screenshots`. It writes the pictures for the README into `docs/assets/screenshots/`; look at them before you commit them.

## Code style

Prettier, ESLint, `rustfmt` and Clippy decide the formatting, and warnings fail the build. Beyond that:

- **Rust:** return errors instead of calling `unwrap` or `expect` outside tests, and document public items.
- **TypeScript:** use function components, and call the backend through `src/lib/tauri.ts`.

## Open a pull request

1. Create a branch from `main`. Name it `feature/<topic>`, `fix/<topic>` or, for planned milestones, `milestone<N>/<task>`.
2. Commit with a [conventional commit](https://www.conventionalcommits.org/) message, such as `fix: restore the clipboard after a failed paste`.
3. Add a line under **Unreleased** in [CHANGELOG.md](CHANGELOG.md) if users will notice the change.
4. Run `npm run ci:local`, push, and fill in the pull request template.

These checks must pass, and your branch must be up to date with `main`, before a pull request can be merged:

- `Checks / Frontend (lint, typecheck, test)`
- `Checks / Rust (fmt, clippy, test)`
- `Playwright (end-to-end)`. If it fails, its report and traces are attached to the run on GitHub
- `Build .deb (ubuntu-22.04)` and `Build .deb (ubuntu-24.04)`, which also install the package

`Rust check (macOS, advisory)` does not block a pull request, because macOS runners can take long to start. The same check does block a release, so look at its result if you change macOS code.

## Releases

Every merge to `main` starts a release. The workflow repeats all checks, including macOS, builds the packages, installs the `.deb` and `.rpm` as a test, and then publishes them on the [Releases page](https://github.com/Muminur/MuttonText/releases).

The commit messages since the last release decide the version number:

| Commit type                                                                      | Version change | Example       |
| -------------------------------------------------------------------------------- | -------------- | ------------- |
| Breaking change: a `BREAKING CHANGE:` footer                                     | Major          | 0.6.4 → 1.0.0 |
| `feat:`                                                                          | Minor          | 0.6.4 → 0.7.0 |
| `fix:`, `perf:`, and all others (`docs:`, `refactor:`, `test:`, `ci:`, `chore:`) | Patch          | 0.6.4 → 0.6.5 |

Do not change version numbers by hand. The workflow writes the new version into the packages while it builds them.

## Questions

Open an [issue](https://github.com/Muminur/MuttonText/issues) or ask in your pull request.
