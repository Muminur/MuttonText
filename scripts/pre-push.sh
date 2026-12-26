#!/usr/bin/env bash
# Quick check before pushing: the offline CI without its network-dependent steps.
# To run it on every "git push", create an executable .git/hooks/pre-push containing:
#   #!/bin/sh
#   exec bash scripts/pre-push.sh
# Arguments are ignored on purpose: git passes a remote name and URL to the hook.
set -euo pipefail

exec bash "$(dirname -- "${BASH_SOURCE[0]}")/ci-local.sh" --no-install --offline
