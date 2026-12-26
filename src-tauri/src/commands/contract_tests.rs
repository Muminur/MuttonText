//! Checks that the frontend calls the commands the way they are declared.
//!
//! Tauri finds a command by its name and ignores arguments that it does not know,
//! so a mistake in `src/lib/tauri.ts` would only show up in the running app, and
//! an ignored argument not even there. These tests compare the source code of both
//! sides.

use std::collections::{BTreeMap, BTreeSet};

const APP: &str = include_str!("../lib.rs");
const WRAPPERS: &str = include_str!("../../../src/lib/tauri.ts");

/// Every file with commands. A command in another file is reported as missing.
const COMMANDS: [&str; 9] = [
    include_str!("combo_commands.rs"),
    include_str!("data_commands.rs"),
    include_str!("engine_commands.rs"),
    include_str!("group_commands.rs"),
    include_str!("picker_commands.rs"),
    include_str!("preferences_commands.rs"),
    include_str!("shortcut_commands.rs"),
    include_str!("startup_commands.rs"),
    include_str!("tray_commands.rs"),
];

/// Commands that the frontend does not use.
const WITHOUT_WRAPPER: [&str; 17] = [
    "export_combos",
    "get_default_picker_shortcut",
    "get_group",
    "get_picker_shortcut",
    "get_tray_menu_items",
    "get_tray_state",
    "is_shortcut_enabled",
    "open_picker_window",
    "pause_engine",
    "register_picker_shortcut",
    "restart_engine",
    "resume_engine",
    "set_shortcut_enabled",
    "set_tray_enabled",
    "start_engine",
    "stop_engine",
    "unregister_picker_shortcut",
];

/// Splits at the commas that are not inside of brackets.
fn split_list(list: &str) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut depth = 0;
    for c in list.chars() {
        match c {
            '<' | '(' | '{' | '[' => depth += 1,
            '>' | ')' | '}' | ']' => depth -= 1,
            _ => {}
        }
        if c == ',' && depth == 0 {
            parts.push(String::new());
        } else {
            parts.last_mut().unwrap().push(c);
        }
    }
    let parts = parts.iter().map(|part| part.trim().to_string());
    parts.filter(|part| !part.is_empty()).collect()
}

/// Returns the text up to the bracket that closes the one before `text`.
fn up_to_closing_bracket(text: &str) -> &str {
    let mut depth = 1;
    for (i, c) in text.char_indices() {
        match c {
            '(' | '{' | '[' => depth += 1,
            ')' | '}' | ']' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return &text[..i];
        }
    }
    panic!("a bracket is not closed: {text}");
}

fn camel_case(name: &str) -> String {
    let mut words = name.split('_');
    let first = words.next().unwrap_or_default().to_string();
    words.fold(first, |name, word| {
        name + &word[..1].to_uppercase() + &word[1..]
    })
}

/// The commands that `run` registers.
fn registered() -> BTreeSet<String> {
    let (_, list) = APP.split_once("generate_handler![").unwrap();
    let commands = up_to_closing_bracket(list).lines().filter_map(|line| {
        let path = line.trim().strip_prefix("commands::")?;
        path.trim_end_matches(',').rsplit("::").next()
    });
    commands.map(str::to_string).collect()
}

/// The declared commands with the arguments that the frontend has to send.
fn declared() -> BTreeMap<String, BTreeSet<String>> {
    let mut commands = BTreeMap::new();
    for source in COMMANDS {
        for declaration in source.split("\n#[tauri::command]").skip(1) {
            let (_, declaration) = declaration.split_once("fn ").unwrap();
            let (name, arguments) = declaration.split_once('(').unwrap();
            let arguments = split_list(up_to_closing_bracket(arguments)).into_iter();
            let sent = arguments.filter_map(|argument| {
                let (name, kind) = argument.split_once(':').unwrap();
                let from_tauri = ["State<", "AppHandle", "Window"];
                let is_sent = !from_tauri.iter().any(|t| kind.contains(t));
                is_sent.then(|| camel_case(name.trim()))
            });
            // A generic command would be called `name<R: Runtime>`.
            let name = name.split('<').next().unwrap().to_string();
            commands.insert(name, sent.collect());
        }
    }
    commands
}

/// The commands that the wrappers call with the arguments that they send.
fn called() -> BTreeMap<String, BTreeSet<String>> {
    let mut commands = BTreeMap::new();
    for call in WRAPPERS.split("invoke(").skip(1) {
        let call = split_list(up_to_closing_bracket(call));
        let name = call[0].trim_matches('"').to_string();
        let object = call.get(1).map_or("", |object| {
            object.trim_start_matches('{').trim_end_matches('}')
        });
        let arguments = split_list(object).into_iter().map(|argument| {
            // It would hide which arguments are sent.
            assert!(!argument.starts_with("..."), "{name}: {argument}");
            argument.split(':').next().unwrap().trim().to_string()
        });
        let arguments = arguments.collect();
        if let Some(other) = commands.insert(name.clone(), arguments) {
            panic!("{name} has two wrappers, the first one sends {other:?}");
        }
    }
    commands
}

#[test]
fn test_every_declared_command_is_registered() {
    let declared: BTreeSet<String> = declared().into_keys().collect();
    assert_eq!(declared, registered());
}

#[test]
fn test_every_registered_command_has_a_wrapper_or_is_listed_here() {
    let called = called().into_keys();
    let mut known: BTreeSet<String> = called.collect();
    for name in WITHOUT_WRAPPER {
        assert!(known.insert(name.to_string()), "{name} has a wrapper");
    }
    assert_eq!(known, registered());
}

#[test]
fn test_every_wrapper_sends_the_arguments_of_its_command() {
    let declared = declared();
    for (name, sent) in called() {
        let expected = declared.get(&name);
        assert_eq!(Some(&sent), expected, "{name}");
    }
}

/// `core:default` only allows reading the state of a window, so without
/// `allow-close`, "Exit" in the menu is rejected. The only pages that the window
/// opens are those of the releases, see `UpdatesTab.tsx`. It needs nothing else:
/// this test is meant to fail when a permission is added.
#[test]
fn test_the_window_may_close_itself_and_open_releases_but_nothing_else() {
    let capability = include_str!("../../capabilities/default.json");
    let capability: serde_json::Value = serde_json::from_str(capability).unwrap();
    assert_eq!(capability["windows"], serde_json::json!(["main"]));
    assert_eq!(
        capability["permissions"],
        serde_json::json!([
            "core:default",
            "core:window:allow-close",
            {
                "identifier": "opener:allow-open-url",
                "allow": [{ "url": "https://github.com/Muminur/MuttonText/releases/*" }]
            }
        ])
    );
}

/// The directives of the content security policy with their sources.
fn content_security_policy() -> BTreeMap<String, Vec<String>> {
    let config = include_str!("../../tauri.conf.json");
    let config: serde_json::Value = serde_json::from_str(config).unwrap();
    let policy = config["app"]["security"]["csp"].as_str().unwrap();
    let directives = policy.split(';').map(|directive| {
        let mut words = directive.split_whitespace().map(str::to_string);
        (words.next().unwrap(), words.collect())
    });
    directives.collect()
}

/// `ipc:` (Linux and macOS) and `http://ipc.localhost` (Windows) are where Tauri
/// sends the calls of commands, see `convertFileSrc` in its `core.js`. Without them,
/// every call fails once and then takes the slower way over `postMessage`.
#[test]
fn test_content_security_policy_allows_what_the_app_uses_and_nothing_else() {
    let sources = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let expected = BTreeMap::from([
        ("default-src".to_string(), sources(&["'self'"])),
        (
            "style-src".to_string(),
            sources(&["'self'", "'unsafe-inline'"]),
        ),
        (
            "connect-src".to_string(),
            sources(&["ipc:", "http://ipc.localhost", "https://api.github.com"]),
        ),
    ]);
    assert_eq!(content_security_policy(), expected);
}

/// Whatever the policy will be: these sources would make it useless.
#[test]
fn test_content_security_policy_has_no_dangerous_sources() {
    let policy = content_security_policy();
    // Without it, everything that no other directive mentions would be allowed.
    assert_eq!(policy["default-src"], ["'self'"]);
    for (directive, sources) in policy {
        for source in sources {
            assert_ne!(source, "'unsafe-eval'", "{directive}");
            assert!(!source.contains('*'), "{directive} {source}");
            assert!(
                source != "http:" && source != "https:",
                "{directive} {source}"
            );
            assert!(
                !source.starts_with("http://") || source == "http://ipc.localhost",
                "{directive} {source}"
            );
            assert!(
                source != "'unsafe-inline'" || directive == "style-src",
                "{directive} {source}"
            );
        }
    }
}
