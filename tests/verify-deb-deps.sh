#!/bin/bash
# Verify that the programs MuttonText runs are declared as dependencies in tauri.conf.json:
# xdotool, and xprop, which is in x11-utils on Debian and Ubuntu.

set -e

for package in xdotool x11-utils xprop; do
    if ! grep -q "\"$package\"" src-tauri/tauri.conf.json; then
        echo "ERROR: $package not found in the package dependencies"
        exit 1
    fi
done

echo "✓ xdotool and xprop dependencies verified"
