//! Focus detection for Linux by means of the programs `xdotool` and `xprop`.
//!
//! This compiles on every platform, so that it can be tested everywhere.

use std::time::Duration;

use crate::platform::keyboard_hook::{FocusDetector, PlatformError, WindowInfo};
use crate::utils::process;

/// How long each of the two programs may take. They normally need a few
/// milliseconds; meanwhile, an expansion is waiting.
const FOCUS_QUERY_TIMEOUT: Duration = Duration::from_millis(500);

/// Runs a program with arguments and returns its output.
type Run = Box<dyn Fn(&str, &[&str]) -> Result<String, String> + Send + Sync>;

/// Asks the X server for the active window.
///
/// This fails if the window has no name that an excluded application could be
/// compared with. That includes the windows of Wayland applications.
pub struct X11FocusDetector {
    run: Run,
}

impl X11FocusDetector {
    pub fn new() -> Self {
        Self {
            run: Box::new(|program, args| {
                process::run(program, args, FOCUS_QUERY_TIMEOUT).map_err(|e| e.to_string())
            }),
        }
    }
}

impl Default for X11FocusDetector {
    fn default() -> Self {
        Self::new()
    }
}

impl FocusDetector for X11FocusDetector {
    fn get_active_window_info(&self) -> Result<WindowInfo, PlatformError> {
        let run =
            |program, args: &[&str]| (self.run)(program, args).map_err(PlatformError::Internal);
        let output = run("xdotool", &["getactivewindow"])?;
        let id = output.trim();
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
            return Err(PlatformError::Internal("there is no active window".into()));
        }
        let names = ["_NET_WM_NAME", "WM_NAME", "WM_CLASS", "_NET_WM_PID"];
        let properties = run("xprop", &[&["-id", id], &names[..]].concat())?;
        parse_window(&properties)
            .ok_or_else(|| PlatformError::Internal("the active window has no WM_CLASS".into()))
    }
}

/// Reads the properties of a window as printed by `xprop`. Returns `None` if there
/// is no class, which is what identifies the application.
fn parse_window(properties: &str) -> Option<WindowInfo> {
    // Each line is like: WM_CLASS(STRING) = "instance", "class"
    let value = |name: &str| {
        properties.lines().find_map(|line| {
            let value = line.strip_prefix(name)?.strip_prefix('(')?;
            Some(value.split_once('=')?.1.trim())
        })
    };
    let title = value("_NET_WM_NAME").or_else(|| value("WM_NAME"));
    let app_name = value("WM_CLASS").and_then(|names| parse_strings(names).pop())?;
    if app_name.is_empty() {
        return None;
    }
    Some(WindowInfo {
        title: title
            .and_then(|title| parse_strings(title).pop())
            .unwrap_or_else(|| "Unknown".into()),
        app_name,
        process_id: value("_NET_WM_PID").and_then(|pid| pid.parse().ok()),
    })
}

/// Reads strings such as `"firefox", "Firefox"`. `xprop` puts a backslash in front
/// of quotes and prints special characters as escape sequences.
fn parse_strings(value: &str) -> Vec<String> {
    let mut strings = Vec::new();
    let mut bytes = value.bytes().peekable();
    while bytes.by_ref().any(|b| b == b'"') {
        let mut string = Vec::new();
        while let Some(byte) = bytes.next_if(|b| *b != b'"') {
            if byte != b'\\' {
                string.push(byte);
                continue;
            }
            match bytes.next() {
                Some(b'n') => string.push(b'\n'),
                Some(b't') => string.push(b'\t'),
                Some(first @ b'0'..=b'7') => {
                    let mut code = u32::from(first - b'0');
                    for _ in 0..2 {
                        if let Some(digit) = bytes.next_if(|b| matches!(b, b'0'..=b'7')) {
                            code = code * 8 + u32::from(digit - b'0');
                        }
                    }
                    string.push(code as u8);
                }
                Some(other) => string.push(other),
                None => {}
            }
        }
        bytes.next();
        strings.push(String::from_utf8_lossy(&string).into_owned());
    }
    strings
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn test_parse_strings() {
        for (value, expected) in [
            (r#""Firefox""#, &["Firefox"][..]),
            (r#""firefox", "Firefox""#, &["firefox", "Firefox"]),
            (r#""a=b - Editor""#, &["a=b - Editor"]),
            (r#""a=b \"q\" c""#, &["a=b \"q\" c"]),
            (r#""a, b", "c""#, &["a, b", "c"]),
            (r#""C:\\", "x""#, &["C:\\", "x"]),
            (r#""", "x""#, &["", "x"]),
            (r#""one\ntwo\tthree""#, &["one\ntwo\tthree"]),
            // Bytes of UTF-8 text in octal numbers
            (r#""caf\303\251 1""#, &["café 1"]),
            ("\"Zoë 漢字\"", &["Zoë 漢字"]),
            ("12345", &[]),
            ("", &[]),
            // Cut off
            (r#""abc"#, &["abc"]),
            (r#""abc\"#, &["abc"]),
        ] {
            assert_eq!(parse_strings(value), expected, "{value}");
        }
    }

    #[test]
    fn test_parse_window() {
        let properties = r#"_NET_WM_NAME(UTF8_STRING) = "x=1 \"y\" - Zoë"
WM_NAME(STRING) = "x=1 - Zo"
WM_CLASS(STRING) = "org.keepassxc", "KeePassXC"
_NET_WM_PID(CARDINAL) = 1234
"#;
        let window = parse_window(properties).unwrap();
        assert_eq!(window.title, "x=1 \"y\" - Zoë");
        assert_eq!(window.app_name, "KeePassXC");
        assert_eq!(window.process_id, Some(1234));
    }

    #[test]
    fn test_parse_window_with_missing_properties() {
        let properties = "_NET_WM_NAME:  not found.\nWM_NAME(STRING) = \"Old\"\n\
             WM_CLASS(STRING) = \"code\"\n_NET_WM_PID:  not found.\n";
        let window = parse_window(properties).unwrap();
        assert_eq!(window.title, "Old");
        assert_eq!(window.app_name, "code");
        assert_eq!(window.process_id, None);

        // A window that cannot be identified, even if its title looks like it
        for properties in [
            "",
            "WM_CLASS:  not found.\nWM_NAME(STRING) = \"a\"\n",
            "WM_CLASS(STRING) = \"\", \"\"\n",
            r#"WM_NAME(STRING) = "WM_CLASS(STRING) = \"x\"""#,
        ] {
            assert_eq!(parse_window(properties), None, "{properties:?}");
        }
    }

    /// A detector that gets these results from the programs. Returns the commands
    /// as well.
    fn detector(
        xdotool: Result<&'static str, &'static str>,
        xprop: Result<&'static str, &'static str>,
    ) -> (X11FocusDetector, Arc<Mutex<Vec<String>>>) {
        let commands = Arc::new(Mutex::new(Vec::new()));
        let log = commands.clone();
        let run = move |program: &str, args: &[&str]| {
            log.lock()
                .unwrap()
                .push(format!("{program} {}", args.join(" ")));
            let result = if program == "xdotool" { xdotool } else { xprop };
            result.map(String::from).map_err(String::from)
        };
        (X11FocusDetector { run: Box::new(run) }, commands)
    }

    #[test]
    fn test_real_programs() {
        // They are missing on most systems, and there may be no active window.
        match X11FocusDetector::new().get_active_window_info() {
            Ok(window) => assert!(!window.app_name.is_empty()),
            Err(error) => assert!(!error.to_string().is_empty()),
        }
    }

    #[test]
    fn test_active_window() {
        let class = "WM_CLASS(STRING) = \"gedit\", \"Gedit\"\n";
        let (detector, commands) = detector(Ok("60817417\n"), Ok(class));
        let window = detector.get_active_window_info().unwrap();
        assert_eq!(window.app_name, "Gedit");
        let commands = commands.lock().unwrap();
        // One of each, and found by means of PATH
        assert_eq!(commands.len(), 2, "{commands:?}");
        assert_eq!(commands[0], "xdotool getactivewindow");
        assert!(
            commands[1].starts_with("xprop -id 60817417 "),
            "{commands:?}"
        );
    }

    #[test]
    fn test_window_that_cannot_be_identified_is_an_error() {
        let class = Ok("WM_CLASS(STRING) = \"gedit\", \"Gedit\"\n");
        for (xdotool, xprop, reason) in [
            (
                Err("xdotool is not installed"),
                class,
                "xdotool is not installed",
            ),
            (
                Ok("1"),
                Err("xprop is not installed"),
                "xprop is not installed",
            ),
            (Ok(""), class, "active window"),
            (Ok("1 -spy"), class, "active window"),
            (Ok("1"), Ok("WM_CLASS:  not found.\n"), "WM_CLASS"),
        ] {
            let result = detector(xdotool, xprop).0.get_active_window_info();
            let error = result.expect_err(reason).to_string();
            assert!(error.contains(reason), "{error}");
        }
    }
}
