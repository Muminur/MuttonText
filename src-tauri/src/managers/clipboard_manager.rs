//! Clipboard management for MuttonText.
//!
//! Provides clipboard read/write with preserve/restore semantics so that
//! the user's clipboard content is not destroyed during snippet expansion.
//!
//! Only one kind of content can be put back. An application usually offers the
//! same thing in several formats, of which `ClipboardManager::preserve` keeps the
//! most useful one it can read: files, text with its HTML, or an image. Formats
//! that arboard does not know, such as RTF, are lost.

use std::borrow::Cow;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use thiserror::Error;

/// Errors arising from clipboard operations.
#[derive(Debug, Error)]
pub enum ClipboardError {
    #[error("Failed to access clipboard: {0}")]
    AccessFailed(String),
    /// The clipboard is empty or has something else on it. These two cannot be
    /// told apart.
    #[error("The clipboard has no content of this kind")]
    NotAvailable,
    #[error("The program that has the content does not answer")]
    NoAnswer,
    #[error("Failed to read clipboard: {0}")]
    ReadFailed(String),
    #[error("Failed to write to clipboard: {0}")]
    WriteFailed(String),
    #[error("No preserved clipboard content to restore")]
    NothingToRestore,
}

/// Content that can be read from the clipboard and written back.
#[derive(Clone, PartialEq)]
pub enum ClipboardContent {
    Text(String),
    /// Formatted text, usually with the same text without formatting.
    Html {
        html: String,
        text: Option<String>,
    },
    Image(ClipboardImage),
    Files(Vec<PathBuf>),
}

#[derive(Clone, PartialEq)]
pub struct ClipboardImage {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

/// Trait abstracting clipboard operations for testability.
pub trait ClipboardProvider: Send {
    /// Reads the current clipboard text content.
    fn read_text(&mut self) -> Result<String, ClipboardError>;
    fn read_html(&mut self) -> Result<String, ClipboardError>;
    fn read_image(&mut self) -> Result<ClipboardImage, ClipboardError>;
    fn read_files(&mut self) -> Result<Vec<PathBuf>, ClipboardError>;
    /// Writes text to the clipboard.
    fn write_text(&mut self, text: &str) -> Result<(), ClipboardError>;
    fn write_content(&mut self, content: &ClipboardContent) -> Result<(), ClipboardError>;
    fn clear(&mut self) -> Result<(), ClipboardError>;
}

impl<P: ClipboardProvider + ?Sized> ClipboardProvider for Box<P> {
    fn read_text(&mut self) -> Result<String, ClipboardError> {
        (**self).read_text()
    }
    fn read_html(&mut self) -> Result<String, ClipboardError> {
        (**self).read_html()
    }
    fn read_image(&mut self) -> Result<ClipboardImage, ClipboardError> {
        (**self).read_image()
    }
    fn read_files(&mut self) -> Result<Vec<PathBuf>, ClipboardError> {
        (**self).read_files()
    }
    fn write_text(&mut self, text: &str) -> Result<(), ClipboardError> {
        (**self).write_text(text)
    }
    fn write_content(&mut self, content: &ClipboardContent) -> Result<(), ClipboardError> {
        (**self).write_content(content)
    }
    fn clear(&mut self) -> Result<(), ClipboardError> {
        (**self).clear()
    }
}

/// Real clipboard provider using arboard.
pub struct ArboardProvider {
    clipboard: arboard::Clipboard,
}

impl ArboardProvider {
    /// Creates a new arboard-backed clipboard provider.
    pub fn new() -> Result<Self, ClipboardError> {
        let clipboard =
            arboard::Clipboard::new().map_err(|e| ClipboardError::AccessFailed(e.to_string()))?;
        Ok(Self { clipboard })
    }

    fn read<T>(
        &mut self,
        read: impl FnOnce(&mut arboard::Clipboard) -> Result<T, arboard::Error>,
    ) -> Result<T, ClipboardError> {
        let started = Instant::now();
        read(&mut self.clipboard).map_err(|e| read_error(e, started.elapsed()))
    }
}

/// On Linux, arboard waits four seconds for the program that has the content. It
/// then says the same as if there was no such content, which is known at once.
const NO_ANSWER_AFTER: Duration = Duration::from_secs(2);

fn read_error(error: arboard::Error, elapsed: Duration) -> ClipboardError {
    match error {
        arboard::Error::ContentNotAvailable if elapsed >= NO_ANSWER_AFTER => {
            ClipboardError::NoAnswer
        }
        arboard::Error::ContentNotAvailable => ClipboardError::NotAvailable,
        e => ClipboardError::ReadFailed(e.to_string()),
    }
}

impl ClipboardProvider for ArboardProvider {
    fn read_text(&mut self) -> Result<String, ClipboardError> {
        self.read(|clipboard| clipboard.get_text())
    }

    fn read_html(&mut self) -> Result<String, ClipboardError> {
        let html = self.read(|clipboard| clipboard.get().html())?;
        Ok(without_arboard_wrapper(&html).to_string())
    }

    fn read_image(&mut self) -> Result<ClipboardImage, ClipboardError> {
        let image = self.read(|clipboard| clipboard.get_image())?;
        Ok(ClipboardImage {
            width: image.width,
            height: image.height,
            rgba: image.bytes.into_owned(),
        })
    }

    fn read_files(&mut self) -> Result<Vec<PathBuf>, ClipboardError> {
        let files = self.read(|clipboard| clipboard.get().file_list())?;
        Ok(files.into_iter().map(without_carriage_return).collect())
    }

    fn write_text(&mut self, text: &str) -> Result<(), ClipboardError> {
        self.clipboard
            .set_text(text)
            .map_err(|e| ClipboardError::WriteFailed(e.to_string()))
    }

    fn write_content(&mut self, content: &ClipboardContent) -> Result<(), ClipboardError> {
        let clipboard = &mut self.clipboard;
        match content {
            ClipboardContent::Text(text) => clipboard.set_text(text),
            ClipboardContent::Html { html, text } => clipboard.set_html(html, text.as_ref()),
            ClipboardContent::Image(image) => clipboard.set_image(arboard::ImageData {
                width: image.width,
                height: image.height,
                bytes: Cow::Borrowed(&image.rgba),
            }),
            ClipboardContent::Files(files) => clipboard.set().file_list(files),
        }
        .map_err(|e| ClipboardError::WriteFailed(e.to_string()))
    }

    fn clear(&mut self) -> Result<(), ClipboardError> {
        self.clipboard
            .clear()
            .map_err(|e| ClipboardError::WriteFailed(e.to_string()))
    }
}

/// On macOS, arboard puts HTML into a document of its own. Without this, every
/// expansion would add another one around the content of the user.
fn without_arboard_wrapper(html: &str) -> &str {
    html.strip_prefix(
        "<html><head><meta http-equiv=\"content-type\" content=\"text/html; charset=utf-8\">\
         </head><body>",
    )
    .and_then(|html| html.strip_suffix("</body></html>"))
    .unwrap_or(html)
}

/// On Linux, the lines of a file list end with CR LF, but arboard splits them at
/// the LF only.
fn without_carriage_return(path: PathBuf) -> PathBuf {
    let trimmed = path.to_str().and_then(|p| p.strip_suffix('\r'));
    trimmed.map(PathBuf::from).unwrap_or(path)
}

/// What was on the clipboard before it was overwritten.
enum Preserved {
    Content(ClipboardContent),
    /// Nothing, or only formats that arboard does not know.
    Empty,
    /// Something that could not be read.
    Unreadable,
}

impl Preserved {
    fn capture(provider: &mut impl ClipboardProvider) -> Self {
        // Each of the other formats would take as long again.
        Self::read(provider).unwrap_or(Self::Unreadable)
    }

    /// Fails if the program that has the content does not answer.
    fn read(provider: &mut impl ClipboardProvider) -> Result<Self, ClipboardError> {
        let mut failed = false;
        // File managers offer the paths as text as well.
        let files = available(provider.read_files(), &mut failed)?.unwrap_or_default();
        if !files.is_empty() {
            return Ok(Self::Content(ClipboardContent::Files(files)));
        }
        // Office programs offer a picture of the text, and browsers offer an HTML
        // tag for a picture.
        let text = available(provider.read_text(), &mut failed)?.filter(|text| !text.is_empty());
        if text.is_none() {
            if let Some(image) = available(provider.read_image(), &mut failed)? {
                return Ok(Self::Content(ClipboardContent::Image(image)));
            }
        }
        let html = match available(provider.read_html(), &mut failed) {
            // The text is better than nothing.
            Err(_) if text.is_some() => None,
            html => html?.filter(|html| !html.is_empty()),
        };
        Ok(match (html, text) {
            (Some(html), text) => Self::Content(ClipboardContent::Html { html, text }),
            (None, Some(text)) => Self::Content(ClipboardContent::Text(text)),
            (None, None) if failed => Self::Unreadable,
            (None, None) => Self::Empty,
        })
    }
}

/// Returns `None` if there is no such content or if it cannot be read. Only fails
/// with `NoAnswer`.
fn available<T>(
    result: Result<T, ClipboardError>,
    failed: &mut bool,
) -> Result<Option<T>, ClipboardError> {
    match result {
        Ok(content) => Ok(Some(content)),
        Err(ClipboardError::NotAvailable) => Ok(None),
        Err(e) => {
            tracing::debug!("Clipboard content cannot be preserved: {}", e);
            *failed = true;
            match e {
                ClipboardError::NoAnswer => Err(e),
                _ => Ok(None),
            }
        }
    }
}

/// Manages clipboard operations with preserve/restore capability.
pub struct ClipboardManager<P: ClipboardProvider> {
    provider: P,
    preserved: Option<Preserved>,
    /// The text that replaced the preserved content.
    replacement: Option<String>,
}

impl ClipboardManager<ArboardProvider> {
    /// Creates a new `ClipboardManager` backed by the system clipboard.
    pub fn new_system() -> Result<Self, ClipboardError> {
        Ok(Self::new(ArboardProvider::new()?))
    }
}

impl<P: ClipboardProvider> ClipboardManager<P> {
    /// Creates a new `ClipboardManager` with the given provider.
    pub fn new(provider: P) -> Self {
        Self {
            provider,
            preserved: None,
            replacement: None,
        }
    }

    pub fn provider_mut(&mut self) -> &mut P {
        &mut self.provider
    }

    /// Reads current clipboard text.
    pub fn read(&mut self) -> Result<String, ClipboardError> {
        tracing::debug!("Reading clipboard");
        self.provider.read_text()
    }

    /// Writes text to the clipboard. If this fails, preserved content is put back.
    pub fn write(&mut self, text: &str) -> Result<(), ClipboardError> {
        tracing::debug!("Writing to clipboard: {} chars", text.len());
        if let Err(e) = self.provider.write_text(text) {
            // The clipboard may have been cleared already.
            if let Err(e) = self.put_back() {
                tracing::debug!("The clipboard was not put back: {}", e);
            }
            return Err(e);
        }
        self.replacement = Some(text.to_string());
        Ok(())
    }

    /// Saves the current clipboard content for later restoration.
    pub fn preserve(&mut self) {
        self.preserved = Some(Preserved::capture(&mut self.provider));
        self.replacement = None;
    }

    /// Returns whether the clipboard can be overwritten without losing anything
    /// that is known to be there.
    pub fn can_restore(&self) -> bool {
        !matches!(self.preserved, Some(Preserved::Unreadable))
    }

    /// Restores previously preserved clipboard content.
    ///
    /// If the user has copied something in the meantime, that is left alone.
    pub fn restore(&mut self) -> Result<(), ClipboardError> {
        if self.preserved.is_none() {
            return Err(ClipboardError::NothingToRestore);
        }
        let replacement = self.replacement.take();
        let is_unchanged = match &replacement {
            Some(text) => self.provider.read_text().is_ok_and(|now| now == *text),
            None => false,
        };
        if !is_unchanged {
            tracing::debug!("The clipboard is not restored: it has other content by now");
            self.preserved = None;
            return Ok(());
        }
        self.put_back()
    }

    fn put_back(&mut self) -> Result<(), ClipboardError> {
        match self.preserved.take() {
            Some(Preserved::Content(content)) => self.provider.write_content(&content),
            Some(Preserved::Empty) => self.provider.clear(),
            Some(Preserved::Unreadable) => {
                tracing::warn!("The previous content of the clipboard is lost");
                self.provider.clear()
            }
            None => Err(ClipboardError::NothingToRestore),
        }
    }

    /// Returns true if there is preserved content waiting to be restored.
    pub fn has_preserved(&self) -> bool {
        self.preserved.is_some()
    }

    /// Reads clipboard text with retry logic.
    ///
    /// Retries up to `retries` times with `delay` between attempts.
    /// This helps on Windows where clipboard access can transiently fail
    /// if another application has it open.
    pub fn read_with_retry(
        &mut self,
        retries: u32,
        delay: Duration,
    ) -> Result<String, ClipboardError> {
        let mut last_err = None;
        for attempt in 0..=retries {
            match self.provider.read_text() {
                Ok(text) => return Ok(text),
                Err(e) => {
                    tracing::debug!(
                        "Clipboard read attempt {}/{} failed: {}",
                        attempt + 1,
                        retries + 1,
                        e
                    );
                    last_err = Some(e);
                    if attempt < retries {
                        thread::sleep(delay);
                    }
                }
            }
        }
        Err(last_err.unwrap_or(ClipboardError::ReadFailed(
            "All retries exhausted".to_string(),
        )))
    }

    /// Writes text to clipboard with retry logic.
    pub fn write_with_retry(
        &mut self,
        text: &str,
        retries: u32,
        delay: Duration,
    ) -> Result<(), ClipboardError> {
        let mut last_err = None;
        for attempt in 0..=retries {
            match self.provider.write_text(text) {
                Ok(()) => return Ok(()),
                Err(e) => {
                    tracing::debug!(
                        "Clipboard write attempt {}/{} failed: {}",
                        attempt + 1,
                        retries + 1,
                        e
                    );
                    last_err = Some(e);
                    if attempt < retries {
                        thread::sleep(delay);
                    }
                }
            }
        }
        Err(last_err.unwrap_or(ClipboardError::WriteFailed(
            "All retries exhausted".to_string(),
        )))
    }
}

/// Default retry count for clipboard operations.
pub const CLIPBOARD_RETRY_COUNT: u32 = 3;

/// Default delay between clipboard retry attempts.
pub const CLIPBOARD_RETRY_DELAY: Duration = Duration::from_millis(50);

/// RAII guard that saves clipboard content on creation and restores on drop.
///
/// Use this to temporarily commandeer the clipboard for snippet insertion
/// while guaranteeing the user's original content is restored afterward.
pub struct ClipboardGuard<'a, P: ClipboardProvider> {
    manager: &'a mut ClipboardManager<P>,
}

impl<'a, P: ClipboardProvider> ClipboardGuard<'a, P> {
    /// Creates a new guard, saving the current clipboard content.
    pub fn new(manager: &'a mut ClipboardManager<P>) -> Self {
        manager.preserve();
        Self { manager }
    }

    /// See `ClipboardManager::can_restore`.
    pub fn can_restore(&self) -> bool {
        self.manager.can_restore()
    }

    /// Writes text to the clipboard until the guard is dropped.
    pub fn write(&mut self, text: &str) -> Result<(), ClipboardError> {
        self.manager.write(text)
    }
}

impl<P: ClipboardProvider> Drop for ClipboardGuard<'_, P> {
    fn drop(&mut self) {
        // There is nothing left to restore if writing failed.
        if self.manager.has_preserved() {
            if let Err(e) = self.manager.restore() {
                tracing::warn!("The clipboard could not be restored: {}", e);
            }
        }
    }
}

/// A clipboard for tests that lives in memory.
#[cfg(test)]
pub(crate) mod mock {
    use super::*;
    use std::sync::{Arc, Mutex, MutexGuard};

    /// Clones share their content, so that a test can keep one to look at.
    #[derive(Clone, Default)]
    pub struct MockClipboard(Arc<Mutex<State>>);

    /// The same content in several formats, and what went on.
    #[derive(Default)]
    pub struct State {
        pub text: Option<String>,
        pub html: Option<String>,
        pub image: Option<ClipboardImage>,
        pub files: Vec<PathBuf>,
        /// The next reads or writes that fail.
        pub failing_reads: u32,
        pub failing_writes: u32,
        /// How many reads the program with the content answers, if it hangs.
        pub hangs_after: Option<u32>,
        pub reads: u32,
        pub writes: u32,
    }

    impl MockClipboard {
        pub fn with_text(text: &str) -> Self {
            let clipboard = Self::default();
            clipboard.state().text = Some(text.to_string());
            clipboard
        }

        pub fn state(&self) -> MutexGuard<'_, State> {
            self.0.lock().unwrap()
        }

        pub fn text(&self) -> Option<String> {
            self.state().text.clone()
        }
    }

    impl State {
        fn read<T>(&mut self, content: Option<T>) -> Result<T, ClipboardError> {
            self.reads += 1;
            if self.hangs_after.is_some_and(|count| self.reads > count) {
                return Err(ClipboardError::NoAnswer);
            }
            if self.failing_reads > 0 {
                self.failing_reads -= 1;
                return Err(ClipboardError::ReadFailed("mock".into()));
            }
            content.ok_or(ClipboardError::NotAvailable)
        }

        /// Copies `content` like another program would.
        pub fn copy(&mut self, content: &ClipboardContent) {
            (self.text, self.html, self.image) = (None, None, None);
            self.files.clear();
            match content.clone() {
                ClipboardContent::Text(text) => self.text = Some(text),
                ClipboardContent::Html { html, text } => {
                    (self.html, self.text) = (Some(html), text);
                }
                ClipboardContent::Image(image) => self.image = Some(image),
                ClipboardContent::Files(files) => self.files = files,
            }
        }
    }

    impl ClipboardProvider for MockClipboard {
        fn read_text(&mut self) -> Result<String, ClipboardError> {
            let mut state = self.state();
            let text = state.text.clone();
            state.read(text)
        }

        fn read_html(&mut self) -> Result<String, ClipboardError> {
            let mut state = self.state();
            let html = state.html.clone();
            state.read(html)
        }

        fn read_image(&mut self) -> Result<ClipboardImage, ClipboardError> {
            let mut state = self.state();
            let image = state.image.clone();
            state.read(image)
        }

        fn read_files(&mut self) -> Result<Vec<PathBuf>, ClipboardError> {
            let mut state = self.state();
            let files = Some(state.files.clone()).filter(|files| !files.is_empty());
            state.read(files)
        }

        fn write_text(&mut self, text: &str) -> Result<(), ClipboardError> {
            self.write_content(&ClipboardContent::Text(text.to_string()))
        }

        /// Like on macOS, the old content is gone if this fails.
        fn write_content(&mut self, content: &ClipboardContent) -> Result<(), ClipboardError> {
            self.clear()?;
            let mut state = self.state();
            state.writes += 1;
            if state.failing_writes > 0 {
                state.failing_writes -= 1;
                return Err(ClipboardError::WriteFailed("mock".into()));
            }
            state.copy(content);
            Ok(())
        }

        fn clear(&mut self) -> Result<(), ClipboardError> {
            let mut state = self.state();
            (state.text, state.html, state.image) = (None, None, None);
            state.files.clear();
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::mock::MockClipboard;
    use super::*;

    fn text(text: &str) -> ClipboardContent {
        ClipboardContent::Text(text.to_string())
    }

    fn html(html: &str, text: Option<&str>) -> ClipboardContent {
        ClipboardContent::Html {
            html: html.to_string(),
            text: text.map(String::from),
        }
    }

    fn image() -> ClipboardContent {
        ClipboardContent::Image(ClipboardImage {
            width: 1,
            height: 2,
            rgba: vec![1, 2, 3, 4, 5, 6, 7, 8],
        })
    }

    fn files() -> ClipboardContent {
        ClipboardContent::Files(vec!["/home/me/a.txt".into(), "/home/me/é.png".into()])
    }

    /// Everything on the clipboard; none of the formats must be left over.
    fn contents(clipboard: &MockClipboard) -> Vec<ClipboardContent> {
        let state = clipboard.state();
        let formatted = state.html.clone().map(|html| ClipboardContent::Html {
            html,
            text: state.text.clone(),
        });
        let plain = state.text.clone().filter(|_| state.html.is_none());
        let files = Some(state.files.clone()).filter(|files| !files.is_empty());
        [
            formatted,
            plain.map(ClipboardContent::Text),
            state.image.clone().map(ClipboardContent::Image),
            files.map(ClipboardContent::Files),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// `assert_eq` would need `Debug`, which could end up in a log.
    #[track_caller]
    fn assert_contents(clipboard: &MockClipboard, expected: &[ClipboardContent]) {
        assert!(
            contents(clipboard) == expected,
            "text: {:?}",
            clipboard.text()
        );
    }

    #[test]
    fn test_read_and_write() {
        let mut mgr = ClipboardManager::new(MockClipboard::with_text("hello"));
        assert_eq!(mgr.read().unwrap(), "hello");
        mgr.write("new content").unwrap();
        assert_eq!(mgr.read().unwrap(), "new content");
    }

    #[test]
    fn test_read_and_write_failure() {
        let clipboard = MockClipboard::with_text("hello");
        clipboard.state().failing_reads = 1;
        clipboard.state().failing_writes = 1;
        let mut mgr = ClipboardManager::new(clipboard);
        assert!(mgr.read().is_err());
        assert!(mgr.write("text").is_err());
    }

    // ── Preserve and restore ─────────────────────────────────────

    #[test]
    fn test_every_kind_of_content_is_restored() {
        for content in [
            text("original"),
            html("<b>original</b>", Some("original")),
            html("<hr>", None),
            image(),
            files(),
        ] {
            let clipboard = MockClipboard::default();
            clipboard.state().copy(&content);
            let mut mgr = ClipboardManager::new(clipboard.clone());

            mgr.preserve();
            assert!(mgr.has_preserved() && mgr.can_restore());
            mgr.write("snippet").unwrap();
            assert_contents(&clipboard, &[text("snippet")]);

            mgr.restore().unwrap();
            assert_contents(&clipboard, &[content]);
            assert!(!mgr.has_preserved());
        }
    }

    #[test]
    fn test_the_most_useful_format_is_restored() {
        type State = mock::State;
        let ClipboardContent::Image(picture) = image() else {
            unreachable!()
        };
        let ClipboardContent::Files(paths) = files() else {
            unreachable!()
        };
        for (offered, expected) in [
            // A file manager
            (
                State {
                    text: Some("/home/me/a.txt".into()),
                    files: paths,
                    ..State::default()
                },
                files(),
            ),
            // An office program
            (
                State {
                    text: Some("cell".into()),
                    html: Some("<td>cell</td>".into()),
                    image: Some(picture.clone()),
                    ..State::default()
                },
                html("<td>cell</td>", Some("cell")),
            ),
            // "Copy image" in a browser
            (
                State {
                    html: Some("<img src='x'>".into()),
                    image: Some(picture),
                    ..State::default()
                },
                image(),
            ),
        ] {
            let clipboard = MockClipboard::default();
            *clipboard.state() = offered;
            let mut mgr = ClipboardManager::new(clipboard.clone());
            mgr.preserve();
            mgr.write("snippet").unwrap();
            mgr.restore().unwrap();
            assert_contents(&clipboard, &[expected]);
        }
    }

    #[test]
    fn test_empty_clipboard_is_empty_again() {
        for before in [MockClipboard::default(), MockClipboard::with_text("")] {
            let mut mgr = ClipboardManager::new(before.clone());
            mgr.preserve();
            assert!(mgr.can_restore());
            mgr.write("snippet").unwrap();
            mgr.restore().unwrap();
            assert_contents(&before, &[]);
        }
    }

    #[test]
    fn test_content_that_cannot_be_read() {
        let clipboard = MockClipboard::default();
        clipboard.state().failing_reads = 4;
        let mut mgr = ClipboardManager::new(clipboard.clone());
        mgr.preserve();
        assert!(!mgr.can_restore());

        // It is lost, but the snippet does not take its place.
        mgr.write("snippet").unwrap();
        mgr.restore().unwrap();
        assert_contents(&clipboard, &[]);

        // Another format of the same content is good enough.
        clipboard.state().copy(&text("original"));
        clipboard.state().failing_reads = 1;
        mgr.preserve();
        assert!(mgr.can_restore());
    }

    /// Every attempt takes several seconds.
    #[test]
    fn test_program_that_does_not_answer_is_asked_once() {
        // The answered reads, and whether they are enough to preserve the text
        for (answered, is_enough) in [(0, false), (1, false), (2, true)] {
            let clipboard = MockClipboard::with_text("original");
            clipboard.state().hangs_after = Some(answered);
            let mut mgr = ClipboardManager::new(clipboard.clone());
            mgr.preserve();
            assert_eq!(clipboard.state().reads, answered + 1);
            assert_eq!(mgr.can_restore(), is_enough, "{answered}");
        }
    }

    #[test]
    fn test_program_that_does_not_answer_is_not_an_empty_clipboard() {
        let error = |seconds| {
            let elapsed = Duration::from_secs(seconds);
            read_error(arboard::Error::ContentNotAvailable, elapsed)
        };
        assert!(matches!(error(0), ClipboardError::NotAvailable));
        assert!(matches!(error(4), ClipboardError::NoAnswer));
        // This one is certain.
        let error = read_error(arboard::Error::ConversionFailure, Duration::from_secs(4));
        assert!(matches!(error, ClipboardError::ReadFailed(_)));
    }

    #[test]
    fn test_what_the_user_copied_in_the_meantime_is_kept() {
        for copied in [text("copied"), image(), html("<b>x</b>", None)] {
            let clipboard = MockClipboard::with_text("original");
            let mut mgr = ClipboardManager::new(clipboard.clone());
            mgr.preserve();
            mgr.write("snippet").unwrap();
            clipboard.state().copy(&copied);
            mgr.restore().unwrap();
            assert_contents(&clipboard, &[copied]);
            assert!(!mgr.has_preserved());
        }
    }

    #[test]
    fn test_nothing_is_written_if_the_clipboard_was_not_used() {
        let clipboard = MockClipboard::with_text("original");
        let mut mgr = ClipboardManager::new(clipboard.clone());
        mgr.preserve();
        mgr.restore().unwrap();
        assert_eq!(clipboard.state().writes, 0);
        assert_contents(&clipboard, &[text("original")]);
    }

    #[test]
    fn test_content_is_put_back_if_it_cannot_be_replaced() {
        let clipboard = MockClipboard::with_text("original");
        clipboard.state().failing_writes = 1;
        let mut mgr = ClipboardManager::new(clipboard.clone());
        mgr.preserve();
        assert!(mgr.write("snippet").is_err());
        assert_contents(&clipboard, &[text("original")]);
    }

    #[test]
    fn test_restore_without_preserve_fails() {
        let mut mgr = ClipboardManager::new(MockClipboard::with_text("content"));
        assert!(matches!(
            mgr.restore(),
            Err(ClipboardError::NothingToRestore)
        ));
        mgr.preserve();
        mgr.restore().unwrap();
        assert!(mgr.restore().is_err());
    }

    #[test]
    fn test_preserve_replaces_previous() {
        let mut mgr = ClipboardManager::new(MockClipboard::with_text("first"));
        mgr.preserve();
        mgr.write("second").unwrap();
        mgr.preserve();
        mgr.write("third").unwrap();
        mgr.restore().unwrap();
        assert_eq!(mgr.read().unwrap(), "second");
    }

    #[test]
    fn test_details_of_arboard() {
        let wrapped = "<html><head><meta http-equiv=\"content-type\" content=\"text/html; \
                       charset=utf-8\"></head><body><b>x</b></body></html>";
        assert_eq!(without_arboard_wrapper(wrapped), "<b>x</b>");
        for html in ["<b>x</b>", "<html><body>x</body></html>", ""] {
            assert_eq!(without_arboard_wrapper(html), html);
        }

        for (path, expected) in [("/a/b\r", "/a/b"), ("/a/b", "/a/b"), ("/a\r/b", "/a\r/b")] {
            assert_eq!(
                without_carriage_return(path.into()),
                PathBuf::from(expected)
            );
        }
    }

    // ── Retry logic tests ────────────────────────────────────────

    #[test]
    fn test_read_with_retry() {
        for (failures, retries, succeeds) in [(0, 3, true), (2, 3, true), (3, 2, false)] {
            let clipboard = MockClipboard::with_text("data");
            clipboard.state().failing_reads = failures;
            let mut mgr = ClipboardManager::new(clipboard);
            let result = mgr.read_with_retry(retries, Duration::from_millis(1));
            assert_eq!(result.is_ok_and(|text| text == "data"), succeeds);
        }
    }

    #[test]
    fn test_write_with_retry() {
        for (failures, retries, succeeds) in [(0, 3, true), (2, 3, true), (3, 2, false)] {
            let clipboard = MockClipboard::default();
            clipboard.state().failing_writes = failures;
            let mut mgr = ClipboardManager::new(clipboard.clone());
            let result = mgr.write_with_retry("new", retries, Duration::from_millis(1));
            assert_eq!(result.is_ok(), succeeds);
            assert_eq!(clipboard.text().is_some(), succeeds);
        }
    }

    // ── ClipboardGuard tests ─────────────────────────────────────

    #[test]
    fn test_clipboard_guard_restores_on_drop() {
        let clipboard = MockClipboard::with_text("original");
        let mut mgr = ClipboardManager::new(clipboard.clone());
        {
            let mut guard = ClipboardGuard::new(&mut mgr);
            guard.write("temporary").unwrap();
            assert_contents(&clipboard, &[text("temporary")]);
        }
        assert_contents(&clipboard, &[text("original")]);
    }

    #[test]
    fn test_clipboard_guard_restores_after_a_panic() {
        let clipboard = MockClipboard::with_text("original");
        let mut mgr = ClipboardManager::new(clipboard.clone());
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut guard = ClipboardGuard::new(&mut mgr);
            guard.write("temporary").unwrap();
            panic!("while the clipboard is in use");
        }));
        assert!(result.is_err());
        assert_contents(&clipboard, &[text("original")]);
    }
}
