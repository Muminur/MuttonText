//! A keyboard hook for a listener that can neither be stopped nor run twice.
//!
//! On Linux, `rdev::listen` blocks until there is an error, and it keeps its
//! callback in a global variable. A second call would replace the callback while
//! the first one may be using it, and from then on both would report every key to
//! the new one. That is why it is only called by the first hook that is started.
//! Stopping a hook and starting the next one just changes who gets the events.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

use crate::platform::keyboard_hook::{KeyEvent, KeyboardHook, ModifierTracker, PlatformError};
use crate::platform::rdev_common::to_key_event;

/// Gets every event of the system.
pub type OnEvent = Box<dyn Fn(&rdev::EventType) + Send>;

/// Reports events until something goes wrong and returns the reason.
type Listen = Box<dyn Fn(OnEvent) -> Result<(), String> + Send + Sync>;

type KeyCallback = Arc<dyn Fn(KeyEvent) + Send + Sync>;

/// Runs the listener and passes its events to the hook that was started last.
pub struct SharedListener {
    listen: Listen,
    state: Mutex<State>,
    modifiers: Arc<ModifierTracker>,
}

#[derive(Default)]
struct State {
    /// Whether the thread with the listener is running.
    is_listening: bool,
    last_id: u64,
    /// The hook that gets the events.
    active: Option<(u64, KeyCallback)>,
    /// The hook that lost its events and why.
    failure: Option<(u64, String)>,
}

impl SharedListener {
    fn new(listen: impl Fn(OnEvent) -> Result<(), String> + Send + Sync + 'static) -> Arc<Self> {
        Arc::new(Self {
            listen: Box::new(listen),
            state: Mutex::default(),
            modifiers: Arc::default(),
        })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Passes the events to `callback` from now on. Returns an ID for `stop`.
    fn start(self: &Arc<Self>, callback: KeyCallback) -> Result<u64, PlatformError> {
        let mut state = self.state();
        if !state.is_listening {
            // Nobody has seen the events until now.
            self.modifiers.release_all();
            let listener = self.clone();
            std::thread::Builder::new()
                .name("muttontext-listener".into())
                .spawn(move || listener.run())
                .map_err(|e| PlatformError::Internal(e.to_string()))?;
            state.is_listening = true;
        }
        state.last_id += 1;
        state.failure = None;
        state.active = Some((state.last_id, callback));
        Ok(state.last_id)
    }

    /// Runs the listener until it fails.
    fn run(self: Arc<Self>) {
        let listener = self.clone();
        let on_event = Box::new(move |event: &rdev::EventType| listener.pass_on(event));
        let reason = match catch_unwind(AssertUnwindSafe(|| (self.listen)(on_event))) {
            Ok(Err(reason)) => reason,
            Ok(Ok(())) => "the listener ended".into(),
            Err(_) => "the listener crashed".into(),
        };
        tracing::error!("The keyboard can no longer be read: {}", reason);
        let mut state = self.state();
        state.is_listening = false;
        state.failure = state.active.take().map(|(id, _)| (id, reason));
    }

    fn pass_on(&self, event: &rdev::EventType) {
        let Some(event) = to_key_event(event, &self.modifiers) else {
            return;
        };
        // The callback runs without the lock: whoever starts or stops a hook must
        // not have to wait for it.
        let callback = self.state().active.as_ref().map(|(_, c)| c.clone());
        if let Some(callback) = callback {
            callback(event);
        }
    }

    /// Returns whether the hook was active.
    fn stop(&self, id: u64) -> bool {
        let mut state = self.state();
        state.active.take_if(|(active, _)| *active == id).is_some()
    }

    fn is_active(&self, id: u64) -> bool {
        let state = self.state();
        state
            .active
            .as_ref()
            .is_some_and(|(active, _)| *active == id)
    }
}

/// A hook that gets the events of a listener which is shared by all hooks.
pub struct SharedListenerHook {
    listener: Arc<SharedListener>,
    /// The ID from the last start.
    id: Option<u64>,
}

impl SharedListenerHook {
    /// Creates a hook for all keys and mouse buttons of the system.
    pub fn system() -> Self {
        static LISTENER: LazyLock<Arc<SharedListener>> =
            LazyLock::new(|| SharedListener::new(listen_to_system));
        Self::with_listener(&LISTENER)
    }

    fn with_listener(listener: &Arc<SharedListener>) -> Self {
        Self {
            listener: listener.clone(),
            id: None,
        }
    }
}

fn listen_to_system(on_event: OnEvent) -> Result<(), String> {
    rdev::listen(move |event| on_event(&event.event_type)).map_err(|e| describe(&e))
}

/// Explains why the listener did not start.
fn describe(error: &rdev::ListenError) -> String {
    use rdev::ListenError;
    match error {
        ListenError::MissingDisplayError | ListenError::KeyboardError => {
            "there is no connection to an X server; in a Wayland session, MuttonText needs XWayland"
                .into()
        }
        ListenError::XRecordExtensionError => {
            "the X server does not have the RECORD extension".into()
        }
        other => format!("the system does not report the keys ({other:?})"),
    }
}

impl KeyboardHook for SharedListenerHook {
    fn start(
        &mut self,
        callback: Box<dyn Fn(KeyEvent) + Send + Sync>,
    ) -> Result<(), PlatformError> {
        if self.is_running() {
            return Err(PlatformError::AlreadyRunning);
        }
        self.id = Some(self.listener.start(Arc::from(callback))?);
        Ok(())
    }

    fn stop(&mut self) -> Result<(), PlatformError> {
        match self.id {
            Some(id) if self.listener.stop(id) => Ok(()),
            _ => Err(PlatformError::NotRunning),
        }
    }

    fn is_running(&self) -> bool {
        self.id.is_some_and(|id| self.listener.is_active(id))
    }

    fn failure(&self) -> Option<String> {
        let state = self.listener.state();
        let (id, reason) = state.failure.as_ref()?;
        (Some(*id) == self.id).then(|| reason.clone())
    }

    fn modifiers(&self) -> Option<Arc<ModifierTracker>> {
        Some(self.listener.modifiers.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::keyboard_hook::KeyEventType;
    use rdev::EventType::{KeyPress, KeyRelease};
    use rdev::Key as RK;
    use std::sync::mpsc::{channel, Receiver, Sender};
    use std::time::{Duration, Instant};

    /// Long enough for any thread to get its turn.
    const TIMEOUT: Duration = Duration::from_secs(20);

    fn wait_until(what: &str, condition: impl Fn() -> bool) {
        let started = Instant::now();
        while !condition() {
            assert!(started.elapsed() < TIMEOUT, "waited in vain: {what}");
            std::thread::yield_now();
        }
    }

    /// Stands for the operating system. Like with `rdev`, every running listener
    /// gets every event.
    struct FakeSystem {
        listener: Arc<SharedListener>,
        callbacks: Arc<Mutex<Vec<OnEvent>>>,
        /// Lets the listener end.
        end: Sender<Result<(), String>>,
    }

    impl FakeSystem {
        fn new() -> Self {
            let callbacks = Arc::new(Mutex::new(Vec::new()));
            let (end, ended) = channel();
            let ended = Mutex::new(ended);
            let running = callbacks.clone();
            let listener = SharedListener::new(move |on_event| {
                running.lock().unwrap().push(on_event);
                let result = ended.lock().unwrap().recv().unwrap_or(Ok(()));
                running.lock().unwrap().clear();
                result
            });
            Self {
                listener,
                callbacks,
                end,
            }
        }

        fn hook(&self) -> SharedListenerHook {
            SharedListenerHook::with_listener(&self.listener)
        }

        fn send(&self, event: rdev::EventType) {
            wait_until("a listener", || !self.callbacks.lock().unwrap().is_empty());
            for on_event in self.callbacks.lock().unwrap().iter() {
                on_event(&event);
            }
        }
    }

    /// Starts the hook. Returns the keys that it reports.
    fn start(hook: &mut SharedListenerHook) -> Receiver<String> {
        let (sender, keys) = channel();
        hook.start(Box::new(move |event| {
            if event.event_type == KeyEventType::Press {
                let modifier = if event.modifiers.ctrl { "Ctrl+" } else { "" };
                let _ = sender.send(format!("{modifier}{}", event.key));
            }
        }))
        .unwrap();
        keys
    }

    fn received(keys: &Receiver<String>) -> Vec<String> {
        keys.try_iter().collect()
    }

    #[test]
    fn test_hook_can_be_started_again_and_gets_every_key_once() {
        let system = FakeSystem::new();
        let mut hook = system.hook();
        assert!(!hook.is_running());
        assert!(matches!(hook.stop(), Err(PlatformError::NotRunning)));

        let first = start(&mut hook);
        assert!(hook.is_running());
        let again = hook.start(Box::new(|_| {}));
        assert!(matches!(again, Err(PlatformError::AlreadyRunning)));
        system.send(KeyPress(RK::KeyA));
        assert_eq!(received(&first), ["a"]);

        hook.stop().unwrap();
        assert!(!hook.is_running());
        assert_eq!(hook.failure(), None);
        system.send(KeyPress(RK::KeyB));
        assert_eq!(received(&first), Vec::<String>::new());

        let second = start(&mut hook);
        system.send(KeyPress(RK::KeyC));
        assert_eq!(received(&first), Vec::<String>::new());
        assert_eq!(received(&second), ["c"]);
        assert_eq!(system.callbacks.lock().unwrap().len(), 1);
    }

    #[test]
    fn test_new_hook_takes_over() {
        let system = FakeSystem::new();
        let (mut old, mut new) = (system.hook(), system.hook());
        let old_keys = start(&mut old);
        let new_keys = start(&mut new);
        system.send(KeyPress(RK::KeyA));
        assert_eq!(received(&old_keys), Vec::<String>::new());
        assert_eq!(received(&new_keys), ["a"]);
        assert_eq!(system.callbacks.lock().unwrap().len(), 1);

        // It is too late for the old one to stop anything.
        assert!(!old.is_running());
        assert!(old.stop().is_err());
        assert!(new.is_running());
    }

    #[test]
    fn test_failure_is_reported_and_can_be_retried() {
        let system = FakeSystem::new();
        let mut hook = system.hook();
        for (result, reason) in [
            (Err("no display".to_string()), "no display"),
            (Ok(()), "the listener ended"),
        ] {
            let keys = start(&mut hook);
            system.send(KeyPress(RK::KeyA));
            assert_eq!(received(&keys), ["a"]);
            assert!(hook.is_running());
            assert_eq!(hook.failure(), None);

            system.end.send(result).unwrap();
            wait_until("the failure", || !hook.is_running());
            assert_eq!(hook.failure().as_deref(), Some(reason));
            assert!(matches!(hook.stop(), Err(PlatformError::NotRunning)));
        }
    }

    #[test]
    fn test_panic_of_the_listener_is_a_failure() {
        let listener = SharedListener::new(|_| panic!("on purpose"));
        let mut hook = SharedListenerHook::with_listener(&listener);
        let _keys = start(&mut hook);
        wait_until("the failure", || !hook.is_running());
        assert_eq!(hook.failure().as_deref(), Some("the listener crashed"));
    }

    #[test]
    fn test_modifiers_are_tracked_while_no_hook_is_running() {
        let system = FakeSystem::new();
        let mut hook = system.hook();
        let keys = start(&mut hook);
        system.send(KeyPress(RK::ControlLeft));
        system.send(KeyPress(RK::KeyA));
        assert_eq!(received(&keys), ["Ctrl+a"]);

        hook.stop().unwrap();
        system.send(KeyRelease(RK::ControlLeft));
        let keys = start(&mut hook);
        system.send(KeyPress(RK::KeyA));
        assert_eq!(received(&keys), ["a"]);
    }

    #[test]
    fn test_modifiers_are_released_when_the_listener_starts_again() {
        let system = FakeSystem::new();
        let mut hook = system.hook();
        let _keys = start(&mut hook);
        system.send(KeyPress(RK::ControlLeft));
        assert!(hook.modifiers().unwrap().current().ctrl);
        system.end.send(Ok(())).unwrap();
        wait_until("the end", || !hook.is_running());

        let keys = start(&mut hook);
        system.send(KeyPress(RK::KeyA));
        assert_eq!(received(&keys), ["a"]);
    }

    #[test]
    fn test_hook_can_be_used_while_a_key_is_processed() {
        let system = FakeSystem::new();
        let mut hook = system.hook();
        let listener = system.listener.clone();
        let (sender, stopped) = channel();
        hook.start(Box::new(move |_| {
            let (listener, sender) = (listener.clone(), sender.clone());
            let (done, is_done) = channel();
            std::thread::spawn(move || done.send(listener.is_active(1)));
            let _ = sender.send(is_done.recv_timeout(TIMEOUT / 10));
        }))
        .unwrap();
        system.send(KeyPress(RK::KeyA));
        assert_eq!(stopped.recv_timeout(TIMEOUT), Ok(Ok(true)));
    }

    #[test]
    fn test_reasons_name_what_is_missing() {
        use rdev::ListenError::*;
        for (error, part) in [
            (MissingDisplayError, "X server"),
            (KeyboardError, "XWayland"),
            (XRecordExtensionError, "RECORD"),
            (RecordContextError, "RecordContextError"),
        ] {
            assert!(describe(&error).contains(part), "{error:?}");
        }
    }
}
