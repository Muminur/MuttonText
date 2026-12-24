//! Counting how often combos are used.
//!
//! The engine reports every expansion through a channel, so it never has to wait.
//! The count is changed at once, but the library is a single file that can only be
//! written as a whole. It is therefore saved some time after an expansion, together
//! with those that follow until then, and when the app is closed.

use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use uuid::Uuid;

use crate::commands::AppState;

/// How long a use may stay unsaved. A crash loses the uses of this time.
pub const SAVE_DELAY: Duration = Duration::from_secs(30);

/// Counts the `uses` until nobody can send any more.
pub fn record_uses(uses: Receiver<Uuid>, library: &AppState, save_delay: Duration) {
    // When the first of the unsaved uses has to be saved.
    let mut save_at: Option<Instant> = None;
    loop {
        let received = match save_at {
            Some(time) => uses.recv_timeout(time.saturating_duration_since(Instant::now())),
            None => uses.recv().map_err(RecvTimeoutError::from),
        };
        match received {
            Ok(id) => {
                if let Err(e) = library.record_use(id) {
                    tracing::warn!("The use of a combo was not counted: {}", e);
                }
                save_at.get_or_insert_with(|| Instant::now() + save_delay);
            }
            Err(error) => {
                save_uses(library);
                save_at = None;
                if error == RecvTimeoutError::Disconnected {
                    return;
                }
            }
        }
    }
}

/// Saves the uses that have been counted. The next time tries again if this fails.
pub fn save_uses(library: &AppState) {
    if let Err(e) = library.save_uses() {
        tracing::warn!("The use counts could not be saved: {}", e);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::managers::combo_manager::ComboManager;
    use crate::managers::combo_storage::ComboStorage;
    use crate::models::matching::MatchingMode;
    use std::path::PathBuf;
    use std::sync::mpsc::channel;

    struct Library {
        state: AppState,
        combo: Uuid,
        file: PathBuf,
        _dir: tempfile::TempDir,
    }

    impl Library {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let file = dir.path().join("combos.json");
            let mut manager = ComboManager::new(ComboStorage::new(file.clone())).unwrap();
            let group = manager.default_group().id;
            let (name, mode) = ("sig".to_string(), MatchingMode::Strict);
            let combo = manager.create_combo(name.clone(), name, "Bye".into(), group, mode, false);
            Self {
                state: AppState::new(manager),
                combo: combo.unwrap().id,
                file,
                _dir: dir,
            }
        }

        fn uses(&self) -> u64 {
            let combo = self.state.read(|m| m.get_combo(self.combo));
            combo.unwrap().unwrap().use_count
        }

        fn saved_uses(&self) -> u64 {
            let library = ComboStorage::new(self.file.clone()).load().unwrap();
            library.combos[0].use_count
        }
    }

    fn wait_until(condition: impl Fn() -> bool) {
        let started = Instant::now();
        while !condition() {
            assert!(started.elapsed().as_secs() < 20, "waited for too long");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn test_uses_are_counted_at_once_and_saved_at_the_end() {
        let library = Library::new();
        let (sender, uses) = channel();
        std::thread::scope(|scope| {
            scope.spawn(|| record_uses(uses, &library.state, Duration::from_secs(3600)));
            for _ in 0..3 {
                sender.send(library.combo).unwrap();
            }
            wait_until(|| library.uses() == 3);
            assert_eq!(library.saved_uses(), 0);
            drop(sender);
        });
        assert_eq!(library.saved_uses(), 3);
    }

    #[test]
    fn test_uses_are_saved_after_the_delay() {
        let library = Library::new();
        let (sender, uses) = channel();
        std::thread::scope(|scope| {
            scope.spawn(|| record_uses(uses, &library.state, Duration::from_millis(20)));
            for count in 1..=2 {
                sender.send(library.combo).unwrap();
                wait_until(|| library.saved_uses() == count);
            }
            drop(sender);
        });
    }

    #[test]
    fn test_save_uses_at_the_exit() {
        let library = Library::new();
        library.state.record_use(library.combo).unwrap();
        save_uses(&library.state);
        assert_eq!(library.saved_uses(), 1);
    }
}
