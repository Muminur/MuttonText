#!/usr/bin/env bash
#
# Offline CI: runs the gates of .github/workflows/checks.yml on this machine.
#
# KEEP IN SYNC with .github/workflows/checks.yml. Every run_step below carries the name
# and the command of one workflow step, in the same order. Change both files together.
# Workflow steps with no counterpart here only prepare or serve the hosted runner:
# checkout, tool installation, caches and the coverage upload.
#
# The one exception is --e2e, which is off by default because it needs a downloaded
# browser. It runs the test step of the job "Playwright (end-to-end)" in
# .github/workflows/build-and-test.yml. Keep that in sync too.
#
# Has to run on bash 3.2 (macOS) and in Git Bash (Windows).

set -euo pipefail

usage() {
  cat <<'EOF'
Usage: scripts/ci-local.sh [options]

Runs the same checks as the GitHub "Checks" workflow, on this machine.

Options:
  --frontend-only  Run only the frontend checks.
  --rust-only      Run only the Rust checks.
  --e2e            Also run the Playwright end-to-end tests. They need a browser that
                   "npx playwright install chromium" has to download once.
  --offline        Do not use the network: skip the dependency audit, and let npm and
                   cargo use only packages that are already downloaded.
  --no-install     Skip "npm ci" and use the existing node_modules.
  -h, --help       Show this help.

CARGO_TARGET_DIR is respected when it is set.
EOF
}

die() {
  printf 'ci-local: %s\n' "$1" >&2
  exit "${2:-1}"
}

RUN_FRONTEND=1
RUN_RUST=1
RUN_E2E=0
OFFLINE=0
INSTALL=1

while [ $# -gt 0 ]; do
  case "$1" in
    --frontend-only) RUN_RUST=0 ;;
    --rust-only) RUN_FRONTEND=0 ;;
    --e2e) RUN_E2E=1 ;;
    --offline) OFFLINE=1 ;;
    --no-install) INSTALL=0 ;;
    -h | --help)
      usage
      exit 0
      ;;
    *)
      usage >&2
      die "unknown option: $1" 2
      ;;
  esac
  shift
done

if [ "$RUN_FRONTEND" -eq 0 ] && [ "$RUN_RUST" -eq 0 ]; then
  die "--frontend-only and --rust-only cannot be combined" 2
fi
if [ "$RUN_FRONTEND" -eq 0 ] && [ "$RUN_E2E" -eq 1 ]; then
  die "--rust-only and --e2e cannot be combined" 2
fi

REPO_ROOT="$(CDPATH='' cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
TAURI_DIR="$REPO_ROOT/src-tauri"

case "$(uname -s)" in
  Linux) HOST=Linux NOT_COMPILED="macOS-only code was not compiled here." ;;
  Darwin) HOST=macOS NOT_COMPILED="Linux-only code was not compiled here." ;;
  *_NT*) HOST=Windows NOT_COMPILED="Linux-only and macOS-only code was not compiled here." ;;
  *) HOST=other NOT_COMPILED="Linux-only and macOS-only code was not compiled here." ;;
esac

# GitHub sets this too. Without it vitest accepts a stray ".only" and writes missing
# snapshots, so a run could pass here and fail there.
export CI=true

if [ "$OFFLINE" -eq 1 ]; then
  export CARGO_NET_OFFLINE=true
fi

# ─── Step runner and summary ──────────────────────────────────────────────────

STEP_RESULTS=()
STEP_LABELS=()
STEP_NOTES=()
FAILED_STEP=""
RUST_COMPILED=0
CREATED_DIST=0

record() { # result, label, note
  STEP_RESULTS+=("$1")
  STEP_LABELS+=("$2")
  STEP_NOTES+=("$3")
}

run_step() { # label, directory, command...
  local label="$1" dir="$2" started=$SECONDS status=0
  shift 2
  printf '\n=== %s ===\n+ %s\n' "$label" "$*"
  (cd "$dir" && "$@") || status=$?
  if [ "$status" -ne 0 ]; then
    FAILED_STEP="$label"
    record FAIL "$label" "exit code $status, $((SECONDS - started))s"
    print_summary
    exit "$status"
  fi
  record PASS "$label" "$((SECONDS - started))s"
}

skip_step() { # label, reason
  printf '\n=== %s ===\nSKIPPED: %s\n' "$1" "$2"
  record SKIP "$1" "$2"
}

print_summary() {
  local i=0
  printf '\n=== Offline CI summary ===\n'
  printf 'Host: %s (%s)\n' "$HOST" "$(uname -sm)"
  if [ "$RUN_FRONTEND" -eq 1 ]; then
    printf 'Node: %s (GitHub uses the latest v20)\n' "$(node --version)"
  fi
  if [ "$RUN_RUST" -eq 1 ]; then
    printf 'Rust: %s (GitHub uses the latest stable)\n' "$(cd "$TAURI_DIR" && rustc --version)"
  fi
  printf '\n'
  while [ "$i" -lt "${#STEP_RESULTS[@]}" ]; do
    printf '  %-4s  %-45s  %s\n' "${STEP_RESULTS[$i]}" "${STEP_LABELS[$i]}" "${STEP_NOTES[$i]}"
    i=$((i + 1))
  done
  printf '\n'
  if [ "$RUN_FRONTEND" -eq 1 ] && [ "$OFFLINE" -eq 1 ]; then
    printf 'WARNING: --offline: the production dependency audit is NOT part of this run.\n'
  fi
  if [ "$RUN_FRONTEND" -eq 0 ]; then
    printf 'WARNING: --rust-only: the frontend was NOT checked.\n'
  elif [ "$RUN_E2E" -eq 0 ]; then
    printf 'NOTE: the end-to-end tests, which GitHub also runs, are NOT part of this run (--e2e).\n'
  fi
  if [ "$RUST_COMPILED" -eq 1 ]; then
    printf 'Platforms: %s\n' "$NOT_COMPILED"
  else
    printf 'Platforms: no Rust code was compiled in this run.\n'
  fi
  if [ -n "$FAILED_STEP" ]; then
    printf 'Result: FAILED at "%s". Later steps did not run.\n' "$FAILED_STEP"
  else
    printf 'Result: PASSED\n'
  fi
}

create_dist_placeholder() {
  mkdir -p dist && echo '<!doctype html><title>MuttonText</title>' >dist/index.html
}

# Remove only what this run created; a real frontend build is never touched.
cleanup() {
  if [ "$CREATED_DIST" -eq 1 ]; then
    rm -f "$REPO_ROOT/dist/index.html"
    rmdir "$REPO_ROOT/dist" 2>/dev/null || true
  fi
}
trap cleanup EXIT

# ─── Preconditions, checked before any slow step ──────────────────────────────

if [ "$RUN_FRONTEND" -eq 1 ]; then
  if ! command -v node >/dev/null || ! command -v npm >/dev/null; then
    die "node and npm are required for the frontend checks (GitHub uses Node 20)"
  fi
  if [ "$INSTALL" -eq 0 ] && [ ! -d "$REPO_ROOT/node_modules" ]; then
    die "--no-install needs an existing node_modules; run once without it"
  fi
fi

# The engine tests open the system clipboard, which on Linux needs an X server.
# One thread: the Wayland-detection tests change DISPLAY for the whole process.
RUST_TEST=(cargo test --lib --tests)
if [ "$RUN_RUST" -eq 1 ]; then
  if ! command -v cargo >/dev/null; then
    die "cargo is required for the Rust checks; install Rust from https://rustup.rs"
  fi
  if [ "$HOST" = Linux ]; then
    if command -v xvfb-run >/dev/null; then
      RUST_TEST=(env RUST_TEST_THREADS=1 xvfb-run -a "${RUST_TEST[@]}")
    elif [ -n "${DISPLAY:-}" ]; then
      printf 'NOTE: xvfb-run not found, so the Rust tests will use your display %s and its clipboard.\n' "$DISPLAY"
      RUST_TEST=(env RUST_TEST_THREADS=1 "${RUST_TEST[@]}")
    else
      die "the Rust tests need an X server: DISPLAY is unset and xvfb-run is missing. Install it with \"sudo apt-get install xvfb xauth\" (Fedora: xorg-x11-server-Xvfb, Arch: xorg-server-xvfb)"
    fi
  fi
fi

# Called once node_modules is there and before the slow steps.
require_browser() {
  (cd "$REPO_ROOT" && node -e '
    const { chromium } = require("@playwright/test");
    process.exit(require("fs").existsSync(chromium.executablePath()) ? 0 : 1);
  ') || die "--e2e needs the browser of Playwright. Install it with \"npx playwright install chromium\" (on Linux, \"npx playwright install --with-deps chromium\" also installs the system libraries), with the same PLAYWRIGHT_BROWSERS_PATH if you use one"
}

# ─── checks.yml, job "Frontend (lint, typecheck, test)" ───────────────────────

if [ "$RUN_FRONTEND" -eq 1 ]; then
  if [ "$INSTALL" -eq 0 ]; then
    skip_step "Frontend: npm ci" "--no-install"
  elif [ "$OFFLINE" -eq 1 ]; then
    run_step "Frontend: npm ci" "$REPO_ROOT" npm ci --offline
  else
    run_step "Frontend: npm ci" "$REPO_ROOT" npm ci
  fi
  if [ "$RUN_E2E" -eq 1 ]; then
    require_browser
  fi
  run_step "Frontend: npm run lint" "$REPO_ROOT" npm run lint
  run_step "Frontend: npm run format:check" "$REPO_ROOT" npm run format:check
  run_step "Frontend: npm run typecheck" "$REPO_ROOT" npm run typecheck
  run_step "Frontend: npm run test:coverage" "$REPO_ROOT" npm run test:coverage
  if [ "$OFFLINE" -eq 1 ]; then
    skip_step "Frontend: Audit production dependencies" "--offline (the audit needs the network)"
  else
    run_step "Frontend: Audit production dependencies" "$REPO_ROOT" \
      npm audit --omit=dev --audit-level=high
  fi
fi

# ─── build-and-test.yml, job "Playwright (end-to-end)" ────────────────────────

if [ "$RUN_E2E" -eq 1 ]; then
  run_step "End-to-end: npm run test:e2e" "$REPO_ROOT" npm run test:e2e
fi

# ─── checks.yml, job "Rust (fmt, clippy, test)" ───────────────────────────────

if [ "$RUN_RUST" -eq 1 ]; then
  if [ -e "$REPO_ROOT/dist" ]; then
    skip_step "Rust: Create placeholder frontend dist" "dist/ already exists"
  else
    CREATED_DIST=1
    run_step "Rust: Create placeholder frontend dist" "$REPO_ROOT" create_dist_placeholder
  fi
  run_step "Rust: Check formatting" "$TAURI_DIR" cargo fmt --check
  RUST_COMPILED=1
  run_step "Rust: Clippy" "$TAURI_DIR" cargo clippy --all-targets -- -D warnings
  run_step "Rust: Test" "$TAURI_DIR" "${RUST_TEST[@]}"
fi

print_summary
