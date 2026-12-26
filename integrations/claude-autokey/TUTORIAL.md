# Tutorial: Claude-Powered Dynamic Text Expansion with MuttonText

> [!WARNING]
> **Experimental, and not expected to work as it is.** These scripts have not been tested with a current AutoKey version. According to the source code of AutoKey 0.95.10 and 0.96.0, the supplied files need changes before a trigger can work: AutoKey does not load the abbreviations, because the `.json` files lack fields it requires (`omitTrigger` and `filter`), and it does not run the code below `if __name__ == "__main__":`. The example in Step 8 has the same problems.
>
> The scripts are separate from the MuttonText app. They send the text you select to the Anthropic API.

This tutorial describes how the integration is meant to work on Debian and Ubuntu: you select rough notes, type `;;email` and a space, and Claude's version replaces them.

## What You'll Build

```
Your rough notes → ;;email → Claude API → Polished email, typed in-place
```

Four triggers, each powered by Claude:

| Trigger    | Input                          | Output                              |
|------------|--------------------------------|-------------------------------------|
| `;;email`  | Bullet point notes             | Full professional email body        |
| `;;tldr`   | Long article or document       | 2–4 concise bullet point summary    |
| `;;reply`  | Message or email you received  | Polite, professional reply draft    |
| `;;fix`    | Text with typos/grammar errors | Corrected text, same tone/meaning   |

---

## Prerequisites

Before starting, make sure you have:

- **Ubuntu** or another Debian-based Linux with an **X11** session
- **Python 3** with `pip` (check: `python3 --version` and `pip --version`)
- An **Anthropic API key** — [get one here](https://console.anthropic.com). Each use of a trigger is billed to your account

The scripts do not need the MuttonText app.

> **Note:** This integration requires X11. Wayland is not supported.

---

## Step 1: Get Your Anthropic API Key

1. Go to [console.anthropic.com](https://console.anthropic.com)
2. Sign up or log in
3. Navigate to **API Keys** → **Create Key**
4. Copy the key (starts with `sk-ant-...`) — you'll need it in Step 3

---

## Step 2: Clone and Run the Installer

Open a terminal and run:

```bash
# Clone the MuttonText repo (if you haven't already)
git clone https://github.com/Muminur/MuttonText.git
cd MuttonText

# Run the installer
bash integrations/claude-autokey/install.sh
```

The installer will:
- Install `autokey-gtk` and `xclip` (system packages)
- Install `anthropic` and `python-dotenv` (Python packages)
- Copy the Claude scripts to AutoKey's data directory
- Copy the configuration files for the `;;email`, `;;tldr`, `;;reply` and `;;fix` abbreviations. The installer prints "abbreviations registered", but it does not check whether AutoKey accepts them
- Create `~/.config/muttontext/.env` for your API key

---

## Step 3: Add Your API Key

The installer creates a config file at `~/.config/muttontext/.env`. Open it and add your key:

```bash
nano ~/.config/muttontext/.env
```

Replace `your_key_here` with your actual API key:

```
ANTHROPIC_API_KEY=sk-ant-api03-xxxxxxxxxxxxxxxx
```

Save and exit (`Ctrl+O`, `Enter`, `Ctrl+X`).

> **Security:** This file has `600` permissions — only your user account can read it. Never share or commit this file.

---

## Step 4: Start AutoKey

AutoKey is the trigger engine that detects your `;;keywords` and fires the Claude scripts.

```bash
autokey-gtk &
```

On most desktops, the AutoKey icon appears in the system tray. The installer does not set AutoKey to start at login; see [Troubleshooting](#autokey-doesnt-start-on-login).

---

## Step 5: Your First Expansion — `;;email`

This is what should happen.

1. **Open a text editor** — gedit, VS Code, Mousepad, or any app where you can type

2. **Type some rough notes**, for example:
   ```
   meeting with sarah tomorrow 3pm
   discuss q1 budget
   need approval for new hire
   bring laptop
   ```

3. **Select all that text** (Ctrl+A or click and drag)

4. **Type `;;email` and a space.** AutoKey waits for a character after the trigger, because the configuration files set `immediate` to `false`

5. **The expected result:**
   - A notification appears: "Claude is writing your email..."
   - The trigger disappears
   - A polished email appears in its place, something like:

   ```
   Dear Sarah,

   I hope this message finds you well. I wanted to confirm our meeting scheduled
   for tomorrow at 3:00 PM.

   During our session, I'd like to discuss the Q1 budget and seek your approval
   for a new hire. Please ensure you bring your laptop as we may need to review
   some documents together.

   Looking forward to our conversation.

   Best regards,
   [Your name]
   ```

> **Tip:** Claude needs some seconds to answer. A notification lets you know that the script is working.

> **Note:** The script types the answer with AutoKey's `keyboard.send_keys`, which treats text such as `<enter>` as a key press and not as text.

---

## Step 6: Try All Four Triggers

### `;;tldr` — Summarize anything

1. Copy a long article, email, or document
2. Paste it into a text editor
3. Select it all
4. Type `;;tldr` and a space

**Example input:**
```
The quarterly earnings report showed strong performance across all divisions.
Revenue increased by 23% year-over-year, driven primarily by the new product
line launched in Q3. Customer acquisition costs dropped by 15% following the
marketing strategy overhaul. However, operational expenses increased by 8%
due to infrastructure investments. The board approved a dividend increase
of $0.05 per share...
```

**Example output:**
```
• Revenue up 23% YoY, driven by Q3 product launch
• Customer acquisition costs down 15% after marketing strategy changes
• Operational expenses up 8% due to infrastructure investment
• Board approved $0.05/share dividend increase
```

---

### `;;reply` — Draft a professional reply

1. Select an email or message you received
2. Type `;;reply` and a space

**Example input (selected text):**
```
Hi, I wanted to follow up on the project proposal I sent last week. Have you
had a chance to review it? We're hoping to kick off by end of month.
```

**Example output:**
```
Thank you for following up on the project proposal. I apologize for the delay
in getting back to you — I've had a chance to review it and find it very
promising.

I'd like to schedule a call this week to discuss a few questions before we
finalize our decision. Would Thursday or Friday work for you?

We're equally eager to move forward and appreciate your patience.

Best regards
```

---

### `;;fix` — Fix grammar and spelling

1. Type something with intentional (or accidental) errors
2. Select it
3. Type `;;fix` and a space

**Example input:**
```
helo, i am writting to inqure about the posibilty of sceduling a meating
next weak to dicuss the propsal you sented last mnth.
```

**Example output:**
```
Hello, I am writing to inquire about the possibility of scheduling a meeting
next week to discuss the proposal you sent last month.
```

---

## Step 7: Error Handling

The scripts handle only one problem themselves. In the other cases Python raises an error, the script stops, and nothing is typed:

| Situation | What happens |
|-----------|-------------|
| Nothing selected | Notification: "No text selected." Nothing is typed |
| Wrong or missing API key | The script stops with an error. Check `~/.config/muttontext/.env` |
| API rate limit hit | The script stops with an error. Try again later |
| xclip not installed | The script stops with an error. Run `sudo apt install xclip` |

The error is reported by AutoKey, not by the scripts.

---

## Step 8: Add Your Own Custom Triggers

You can add custom Claude triggers by creating new scripts.

**Example: `;;formal` — rewrite text in a formal tone**

1. Create `~/.config/autokey/data/claude-snippets/expand_formal.py`:

```python
import sys
sys.path.insert(0, __file__.rsplit("/", 1)[0])
import _claude_lib as lib

PROMPT = (
    "Rewrite the following text in a formal, professional tone. "
    "Preserve the meaning exactly. Output ONLY the rewritten text."
)

def run():
    text = lib.get_selection()
    if not text:
        lib.notify("MuttonText", "No text selected.", urgency="critical")
        return ""
    lib.notify("MuttonText 🎩", "Making it formal...")
    result = lib.ask_claude(PROMPT, text)
    lib.notify("MuttonText 🎩", "Done!")
    return result

if __name__ == "__main__":
    output = run()
    if output:
        keyboard.send_keys(output)  # noqa: F821
```

2. Create `~/.config/autokey/data/claude-snippets/expand_formal.json`:

```json
{
    "type": "script",
    "description": "Claude Formal — rewrite selected text in formal tone",
    "abbreviation": {
        "abbreviations": [";;formal"],
        "backspace": true,
        "ignoreCase": false,
        "immediate": false,
        "triggerInside": false,
        "wordChars": "[\\w]"
    },
    "hotkey": { "modifiers": [], "hotKey": null },
    "modes": [3],
    "usageCount": 0,
    "sendMode": "kb",
    "showInTrayMenu": false,
    "prompt": false,
    "store": {}
}
```

3. Restart AutoKey: `pkill autokey-gtk; autokey-gtk &`

4. Select text, then type `;;formal` and a space.

---

## Troubleshooting

### Trigger types but nothing happens

- Check AutoKey is running: look for its icon in the system tray
- Verify scripts are in place: `ls ~/.config/autokey/data/claude-snippets/`
- Quit AutoKey and start it with `autokey-gtk --verbose` in a terminal to see its messages. "Error while loading json data" means that AutoKey did not accept a configuration file

### "No text selected" notification even when text is selected

- This integration uses X11 primary selection (highlight = selected)
- Make sure you **highlight** text with mouse or keyboard before typing the trigger
- Run `xclip -selection primary -o` in a terminal: it should print the text you selected

### The Claude API returns an error

1. Check your API key is correct:
   ```bash
   cat ~/.config/muttontext/.env
   ```
2. Test the API directly:
   ```bash
   python3 -c "
   from dotenv import load_dotenv
   import os, anthropic
   load_dotenv(os.path.expanduser('~/.config/muttontext/.env'))
   client = anthropic.Anthropic()
   msg = client.messages.create(model='claude-haiku-4-5-20251001', max_tokens=50, messages=[{'role':'user','content':'say hi'}])
   print(msg.content[0].text)
   "
   ```
3. If you get an `AuthenticationError`, update your API key in `~/.config/muttontext/.env`

### AutoKey doesn't start on login

```bash
# The installer does not do this. To start AutoKey when you log in:
mkdir -p ~/.config/autostart
cp /usr/share/applications/autokey-gtk.desktop ~/.config/autostart/
```

---

## How It Is Meant to Work (Technical)

```
User selects text (X11 primary selection)
    ↓
User types ;;email and a space
    ↓
AutoKey detects ";;email" abbreviation
    ↓
AutoKey backspaces the trigger characters
    ↓
AutoKey runs expand_email.py
    ↓
expand_email.py calls get_selection() → xclip reads primary selection
    ↓
notify-send shows "Claude is writing your email..."
    ↓
Anthropic API call: claude-haiku-4-5-20251001
    ↓
Response text returned
    ↓
notify-send shows "Done!"
    ↓
AutoKey types the response via keyboard.send_keys()
```

**Model used:** `claude-haiku-4-5-20251001`, set in `_claude_lib.py`. If the API reports that the model does not exist, replace it with a [current model](https://platform.claude.com/docs/en/about-claude/models/overview)

**Privacy:** Your selected text is sent to the Anthropic API to generate a response. The scripts store nothing on your computer except your API key in `~/.config/muttontext/.env`.

---

## Files Reference

| File | Location | Purpose |
|------|----------|---------|
| `_claude_lib.py` | `~/.config/autokey/data/claude-snippets/` | Shared library: API calls, xclip, notifications |
| `expand_*.py` | `~/.config/autokey/data/claude-snippets/` | One file per trigger |
| `expand_*.json` | `~/.config/autokey/data/claude-snippets/` | AutoKey abbreviation config |
| `.env` | `~/.config/muttontext/` | Your Anthropic API key (chmod 600) |

---

## Getting Help

- **Issues:** [github.com/Muminur/MuttonText/issues](https://github.com/Muminur/MuttonText/issues)
- **AutoKey docs:** [github.com/autokey/autokey/wiki](https://github.com/autokey/autokey/wiki)
- **Anthropic API docs:** [docs.anthropic.com](https://docs.anthropic.com)
