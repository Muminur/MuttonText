# Claude AutoKey Integration for MuttonText

> [!WARNING]
> **Experimental, and not expected to work as it is.** These scripts have not been tested with a current AutoKey version. According to the source code of AutoKey 0.95.10 and 0.96.0, the supplied files need changes before a trigger can work: AutoKey does not load the abbreviations, because the `.json` files lack fields it requires (`omitTrigger` and `filter`), and it does not run the code below `if __name__ == "__main__":`.
>
> The scripts are separate from the MuttonText app. They send the text you select to the Anthropic API.

AutoKey scripts that rewrite selected text with Claude, for Debian and Ubuntu with X11.

The intended use: select text, type a trigger such as `;;email` followed by a space, and AutoKey replaces the text with Claude's answer.

| Trigger    | What it does                              |
|------------|-------------------------------------------|
| `;;email`  | Turns rough notes into a polished email   |
| `;;tldr`   | Summarizes selected text into bullets     |
| `;;reply`  | Drafts a professional reply               |
| `;;fix`    | Fixes grammar and spelling in-place       |

## Quick Start

```bash
git clone https://github.com/Muminur/MuttonText.git
cd MuttonText
bash integrations/claude-autokey/install.sh
```

Then add your Anthropic API key:
```bash
nano ~/.config/muttontext/.env
# Replace 'your_key_here' with your key from https://console.anthropic.com
```

Start AutoKey: `autokey-gtk &`

Select some text, then type `;;email` and a space. AutoKey waits for a character after the trigger, because the configuration files set `immediate` to `false`.

## Full Tutorial

See **[TUTORIAL.md](TUTORIAL.md)** for:
- Step-by-step setup with examples
- Examples of what each trigger is meant to do
- How to add your own custom triggers
- Troubleshooting guide

## Requirements

- Debian or Ubuntu with X11 (the installer uses `apt-get`)
- AutoKey: `sudo apt install autokey-gtk`
- xclip: `sudo apt install xclip`
- Python: `pip install anthropic python-dotenv`
- [Anthropic API key](https://console.anthropic.com)

## Files

| File | Purpose |
|------|---------|
| `install.sh` | Installs the packages and copies the files |
| `_claude_lib.py` | Shared library (API, xclip, notifications) |
| `expand_email.py` | `;;email` trigger script |
| `expand_tldr.py` | `;;tldr` trigger script |
| `expand_reply.py` | `;;reply` trigger script |
| `expand_fix.py` | `;;fix` trigger script |
| `autokey-configs/` | AutoKey abbreviation metadata (copied by the installer) |

## Security

API key stored at `~/.config/muttontext/.env` with `600` permissions (your account only). Selected text is sent to the Anthropic API — see [Anthropic's privacy policy](https://www.anthropic.com/legal/privacy).
