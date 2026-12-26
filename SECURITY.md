# Security policy

## Supported versions

Only the [latest release](https://github.com/Muminur/MuttonText/releases/latest) receives security fixes. Check that the problem still exists there before you report it.

## Report a vulnerability

Please do not describe a security problem in a public issue, discussion or pull request.

1. Open the repository's **Security** tab and choose **Report a vulnerability**, or go directly to the [private report form](https://github.com/Muminur/MuttonText/security/advisories/new).
2. Include your system, the MuttonText version, the steps to reproduce the problem and its impact.

If GitHub does not offer you the form, open an [issue](https://github.com/Muminur/MuttonText/issues) that only says you want to report a security problem. Leave out all details; the maintainer will arrange a private way to send them.

There is no guaranteed response time. Please give us a chance to publish a fix before you make the problem public.

## What the app can access

This helps you judge whether something is a vulnerability.

- **Keyboard.** MuttonText reads the keys you press in all apps, because it has to recognise your keywords. It keeps only the current word in memory, at most 256 characters, and does not save it. On macOS, this needs the Accessibility and Input Monitoring permissions.
- **Clipboard.** With the Clipboard paste method, a snippet is on the clipboard for a moment, and your clipboard text is put back afterwards. The **AppleScript paste** method on macOS leaves the snippet there.
- **Files.** Combos, preferences and backups are plain, unencrypted JSON files in the [data folder](README.md#data-folder). Do not store passwords in snippets.
- **Network.** The app has no account and no telemetry. Its only request goes to `api.github.com`, when you click **Check for Updates**. The app window's content security policy allows no other server.
- **Log.** The app logs to the terminal, including your keywords but not your snippets. With `RUST_LOG=debug` on macOS, it logs every key you press.

## Known limits

These are documented and do not need a private report:

- The list of excluded applications is not a security boundary. See [Excluded applications](README.md#excluded-applications).
- The macOS app is not signed with an Apple Developer ID, and the packages are not signed.

The [AutoKey scripts](integrations/claude-autokey/README.md) are separate from the app. They send the text you select to the Anthropic API.
