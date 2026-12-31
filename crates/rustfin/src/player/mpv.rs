//! Narrow adapter over the libmpv client API.
//!
//! libmpv is loaded at runtime, so building and testing Rustfin needs no native
//! media library. All `unsafe` FFI stays in this module.
//!
//! Ownership: [`Player`] owns the mpv handle, the wakeup callback and the loaded
//! library. Dropping it detaches the callback, destroys the handle (which joins
//! mpv's threads and releases the video surface) and only then frees the rest.
//! Drop it before the window it renders into.

use libloading::Library;
use std::cell::Cell;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::fmt;
use std::path::Path;
use std::ptr;

#[cfg(windows)]
const LIBRARY_NAMES: &[&str] = &["libmpv-2.dll", "mpv-2.dll"];
#[cfg(target_os = "macos")]
const LIBRARY_NAMES: &[&str] = &["libmpv.2.dylib"];
#[cfg(not(any(windows, target_os = "macos")))]
const LIBRARY_NAMES: &[&str] = &["libmpv.so.2"];

// Values from mpv/client.h.
const EVENT_NONE: c_int = 0;
const EVENT_LOG_MESSAGE: c_int = 2;
const EVENT_START_FILE: c_int = 6;
const EVENT_END_FILE: c_int = 7;
const EVENT_FILE_LOADED: c_int = 8;
const END_FILE_REASON_ERROR: c_int = 4;

#[repr(C)]
struct RawEvent {
    event_id: c_int,
    error: c_int,
    reply_userdata: u64,
    data: *mut c_void,
}

/// Leading fields of `mpv_event_start_file`.
#[repr(C)]
struct RawStartFile {
    playlist_entry_id: i64,
}

/// Leading fields of `mpv_event_end_file`.
#[repr(C)]
struct RawEndFile {
    reason: c_int,
    error: c_int,
    playlist_entry_id: i64,
}

/// Leading fields of `mpv_event_log_message`.
#[repr(C)]
struct RawLogMessage {
    prefix: *const c_char,
    level: *const c_char,
    text: *const c_char,
}

type Handle = *mut c_void;
type WakeupCallback = unsafe extern "C" fn(*mut c_void);
type Wakeup = Box<dyn Fn() + Send + Sync>;

struct Api {
    create: unsafe extern "C" fn() -> Handle,
    initialize: unsafe extern "C" fn(Handle) -> c_int,
    terminate_destroy: unsafe extern "C" fn(Handle),
    set_option_string: unsafe extern "C" fn(Handle, *const c_char, *const c_char) -> c_int,
    command: unsafe extern "C" fn(Handle, *const *const c_char) -> c_int,
    get_property_string: unsafe extern "C" fn(Handle, *const c_char) -> *mut c_char,
    free: unsafe extern "C" fn(*mut c_void),
    wait_event: unsafe extern "C" fn(Handle, f64) -> *mut RawEvent,
    request_log_messages: unsafe extern "C" fn(Handle, *const c_char) -> c_int,
    set_wakeup_callback: unsafe extern "C" fn(Handle, Option<WakeupCallback>, *mut c_void),
    error_string: unsafe extern "C" fn(c_int) -> *const c_char,
    // Keeps the function pointers above valid. Declared last, unloaded last.
    _library: Library,
}

impl Api {
    fn load() -> Result<Self, PlayerError> {
        let mut failures = Vec::new();
        for name in LIBRARY_NAMES {
            match open_library(name) {
                // SAFETY: the signatures match mpv/client.h for client API 2.x.
                Ok(library) => return unsafe { Self::resolve(library) },
                Err(error) => failures.push(format!("{name}: {error}")),
            }
        }
        Err(PlayerError(format!(
            "could not load libmpv ({}). See \"Install libmpv\" in the README",
            failures.join("; ")
        )))
    }

    unsafe fn resolve(library: Library) -> Result<Self, PlayerError> {
        macro_rules! symbol {
            ($name:literal) => {
                // SAFETY: the target field supplies the type declared in client.h.
                *unsafe { library.get($name) }
                    .map_err(|error| PlayerError(format!("incompatible libmpv: {error}")))?
            };
        }
        Ok(Self {
            create: symbol!(b"mpv_create\0"),
            initialize: symbol!(b"mpv_initialize\0"),
            terminate_destroy: symbol!(b"mpv_terminate_destroy\0"),
            set_option_string: symbol!(b"mpv_set_option_string\0"),
            command: symbol!(b"mpv_command\0"),
            get_property_string: symbol!(b"mpv_get_property_string\0"),
            free: symbol!(b"mpv_free\0"),
            wait_event: symbol!(b"mpv_wait_event\0"),
            request_log_messages: symbol!(b"mpv_request_log_messages\0"),
            set_wakeup_callback: symbol!(b"mpv_set_wakeup_callback\0"),
            error_string: symbol!(b"mpv_error_string\0"),
            _library: library,
        })
    }

    fn check(&self, code: c_int, action: &str) -> Result<(), PlayerError> {
        if code >= 0 {
            return Ok(());
        }
        Err(PlayerError(format!("{action}: {}", self.describe(code))))
    }

    fn describe(&self, code: c_int) -> String {
        // SAFETY: mpv_error_string always returns a static C string.
        unsafe { CStr::from_ptr((self.error_string)(code)) }
            .to_string_lossy()
            .into_owned()
    }
}

#[cfg(windows)]
fn open_library(name: &str) -> Result<Library, libloading::Error> {
    use libloading::os::windows::{LOAD_LIBRARY_SEARCH_DEFAULT_DIRS, Library as WindowsLibrary};
    // Search the application and system directories, never the current one.
    // SAFETY: loading libmpv runs only its ordinary initializers.
    unsafe { WindowsLibrary::load_with_flags(name, LOAD_LIBRARY_SEARCH_DEFAULT_DIRS) }
        .map(Library::from)
}

#[cfg(not(windows))]
fn open_library(name: &str) -> Result<Library, libloading::Error> {
    // SAFETY: loading libmpv runs only its ordinary initializers.
    unsafe { Library::new(name) }
}

#[derive(Debug)]
pub struct PlayerError(String);

impl fmt::Display for PlayerError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for PlayerError {}

#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    Loaded,
    Failed(String),
}

#[derive(Clone, Copy)]
pub enum Output {
    /// Render inside the native window with this X11 ID or Win32 handle.
    Window(i64),
    /// Decode without a display or audio device.
    #[cfg(test)]
    Null,
}

/// Tells events of the latest load apart from those of files it replaced.
///
/// mpv numbers playlist entries in increasing order and never reuses a number.
/// Entries older than the latest load are stale; newer ones are that file or
/// what it expanded to (a playlist file).
#[derive(Default)]
struct Correlation {
    /// Entry created by the latest successful load.
    requested: Cell<i64>,
    /// Entry named by the latest start event, which `FILE_LOADED` belongs to.
    started: Cell<i64>,
}

impl Correlation {
    fn is_current(&self, entry: i64) -> bool {
        entry >= self.requested.get()
    }

    /// Records the entry created by a load. If it is unknown, every entry is
    /// treated as stale until a later load succeeds.
    fn request(&self, entry: Option<i64>) -> Result<(), PlayerError> {
        self.requested.set(entry.unwrap_or(i64::MAX));
        entry
            .map(drop)
            .ok_or_else(|| PlayerError("libmpv did not identify the loaded file".into()))
    }
}

pub struct Player {
    api: Api,
    handle: Handle,
    correlation: Correlation,
    // Boxed twice so that the callback receives a stable, thin pointer.
    wakeup: Option<Box<Wakeup>>,
}

impl Player {
    pub fn new(output: Output) -> Result<Self, PlayerError> {
        let api = Api::load()?;
        // SAFETY: no preconditions beyond a "C" numeric locale, the Rust default.
        let handle = unsafe { (api.create)() };
        if handle.is_null() {
            return Err(PlayerError("libmpv could not create a player".into()));
        }
        // From here on, Drop releases the handle on every error path.
        let player = Self {
            api,
            handle,
            correlation: Correlation::default(),
            wakeup: None,
        };

        for (name, value) in [
            // Opened media must not run scripts or external helpers.
            ("load-scripts", "no"),
            ("ytdl", "no"),
            // Rustfin handles all input.
            ("input-default-bindings", "no"),
            ("input-vo-keyboard", "no"),
            ("input-cursor", "no"),
            ("idle", "yes"),
            ("keep-open", "yes"),
            ("hwdec", "auto-safe"),
        ] {
            player.set_option(name, value)?;
        }
        // mpv's own drop handling would load files behind the application's back.
        // It is active for embedded windows on Windows. Versions before 0.36 lack
        // the option, so a rejection is not an error.
        let _ = player.set_option("drag-and-drop", "no");
        match output {
            Output::Window(id) => {
                player.set_option("wid", &id.to_string())?;
                player.set_option("force-window", "yes")?;
                // Stay on X11 even when a Wayland socket is also available.
                if cfg!(target_os = "linux") {
                    player.set_option("vo", "gpu,x11")?;
                    player.set_option("gpu-context", "x11egl")?;
                }
            }
            #[cfg(test)]
            Output::Null => {
                player.set_option("vo", "null")?;
                player.set_option("ao", "null")?;
            }
        }

        // SAFETY: the handle is live and the level is a C string.
        unsafe {
            player.api.check(
                (player.api.request_log_messages)(handle, c"error".as_ptr()),
                "could not enable libmpv logging",
            )?;
            player
                .api
                .check((player.api.initialize)(handle), "could not start libmpv")?;
        }
        Ok(player)
    }

    /// Calls `wakeup` from an mpv thread whenever events are waiting.
    /// The callback must only signal the owner; it must not call into mpv.
    pub fn set_wakeup(&mut self, wakeup: impl Fn() + Send + Sync + 'static) {
        unsafe extern "C" fn trampoline(data: *mut c_void) {
            // SAFETY: `data` points to the boxed callback, which outlives its registration.
            let wakeup = unsafe { &*data.cast::<Wakeup>() };
            wakeup();
        }

        let wakeup: Box<Wakeup> = Box::new(Box::new(wakeup));
        let data = ptr::from_ref::<Wakeup>(&wakeup).cast_mut().cast();
        // SAFETY: replacing the registration is synchronized inside mpv, so the
        // previous callback is unused once this returns and can be dropped.
        unsafe { (self.api.set_wakeup_callback)(self.handle, Some(trampoline), data) };
        self.wakeup = Some(wakeup);
    }

    /// Starts loading a local file. The outcome arrives as an [`Event`].
    ///
    /// If mpv rejects the command, the previous file stays current. If the new
    /// file cannot be identified, playback stops. On success, events still
    /// queued for earlier files are discarded.
    pub fn load(&self, path: &Path) -> Result<(), PlayerError> {
        let path = path_argument(path)?;
        self.command(&[c"loadfile", &path])?;
        // `loadfile` replaced the playlist, so its first entry is the new file.
        let entry = self
            .property(c"playlist/0/id")
            .and_then(|id| id.parse().ok());
        if let Err(error) = self.correlation.request(entry) {
            // Do not keep playing a file whose outcome cannot be reported.
            if let Err(stop) = self.command(&[c"stop"]) {
                eprintln!("rustfin: {stop}");
            }
            return Err(error);
        }
        // The file is loading by now, so failing to unpause must not fail the load.
        if let Err(error) = self.command(&[c"set", c"pause", c"no"]) {
            eprintln!("rustfin: {error}");
        }
        Ok(())
    }

    pub fn toggle_pause(&self) -> Result<(), PlayerError> {
        if self.property(c"eof-reached").as_deref() == Some("yes") {
            self.command(&[c"seek", c"0", c"absolute"])?;
            return self.command(&[c"set", c"pause", c"no"]);
        }
        self.command(&[c"osd-msg", c"cycle", c"pause"])
    }

    pub fn seek(&self, seconds: i32) -> Result<(), PlayerError> {
        // Seeking is meaningless until a file is loaded.
        if self.property(c"time-pos").is_none() {
            return Ok(());
        }
        let seconds = number(seconds);
        self.command(&[c"osd-msg-bar", c"seek", &seconds])
    }

    pub fn show_message(&self, message: &str) -> Result<(), PlayerError> {
        let message = CString::new(message.replace('\0', " "))
            .map_err(|error| PlayerError(error.to_string()))?;
        // Show file names and errors literally, without property expansion.
        self.command(&[c"raw", c"show-text", &message, c"8000"])
    }

    pub fn property(&self, name: &CStr) -> Option<String> {
        // SAFETY: the handle is live; a non-null result is freed with mpv_free.
        unsafe {
            let value = (self.api.get_property_string)(self.handle, name.as_ptr());
            if value.is_null() {
                return None;
            }
            let owned = CStr::from_ptr(value).to_string_lossy().into_owned();
            (self.api.free)(value.cast());
            Some(owned)
        }
    }

    /// Returns the next pending playback event without blocking.
    pub fn poll_event(&self) -> Option<Event> {
        loop {
            // SAFETY: the event and its data stay valid until the next call, and
            // the data type is determined by the event ID.
            unsafe {
                let event = &*(self.api.wait_event)(self.handle, 0.0);
                match event.event_id {
                    EVENT_NONE => return None,
                    EVENT_START_FILE => {
                        let start = &*event.data.cast::<RawStartFile>();
                        self.correlation.started.set(start.playlist_entry_id);
                    }
                    EVENT_FILE_LOADED
                        if self.correlation.is_current(self.correlation.started.get()) =>
                    {
                        return Some(Event::Loaded);
                    }
                    EVENT_END_FILE => {
                        let end = &*event.data.cast::<RawEndFile>();
                        if end.reason == END_FILE_REASON_ERROR
                            && self.correlation.is_current(end.playlist_entry_id)
                        {
                            return Some(Event::Failed(self.api.describe(end.error)));
                        }
                    }
                    EVENT_LOG_MESSAGE => {
                        let log = &*event.data.cast::<RawLogMessage>();
                        eprint!(
                            "libmpv [{}] {}",
                            CStr::from_ptr(log.prefix).to_string_lossy(),
                            CStr::from_ptr(log.text).to_string_lossy()
                        );
                    }
                    _ => {}
                }
            }
        }
    }

    fn set_option(&self, name: &str, value: &str) -> Result<(), PlayerError> {
        let failure = |error: std::ffi::NulError| PlayerError(error.to_string());
        let c_name = CString::new(name).map_err(failure)?;
        let c_value = CString::new(value).map_err(failure)?;
        // SAFETY: the handle is live and both arguments are C strings.
        let code =
            unsafe { (self.api.set_option_string)(self.handle, c_name.as_ptr(), c_value.as_ptr()) };
        self.api
            .check(code, &format!("libmpv rejected {name}={value}"))
    }

    fn command(&self, arguments: &[&CStr]) -> Result<(), PlayerError> {
        let mut pointers: Vec<*const c_char> = arguments.iter().map(|a| a.as_ptr()).collect();
        pointers.push(ptr::null());
        // SAFETY: a null-terminated array of C strings that outlive the call.
        let code = unsafe { (self.api.command)(self.handle, pointers.as_ptr()) };
        self.api.check(code, "playback command failed")
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        // SAFETY: the handle is live and never used after this.
        unsafe {
            (self.api.set_wakeup_callback)(self.handle, None, ptr::null_mut());
            (self.api.terminate_destroy)(self.handle);
        }
    }
}

fn number(value: i32) -> CString {
    CString::new(value.to_string()).expect("digits contain no NUL")
}

#[cfg(unix)]
fn path_argument(path: &Path) -> Result<CString, PlayerError> {
    use std::os::unix::ffi::OsStrExt;
    CString::new(path.as_os_str().as_bytes())
        .map_err(|_| PlayerError("the file path contains a NUL byte".into()))
}

#[cfg(not(unix))]
fn path_argument(path: &Path) -> Result<CString, PlayerError> {
    path.to_str()
        .and_then(|path| CString::new(path).ok())
        .ok_or_else(|| PlayerError("the file path is not valid Unicode".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{Duration, Instant};

    fn wait_for_event(player: &Player) -> Event {
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            if let Some(event) = player.poll_event() {
                return event;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("no playback event within 10 seconds");
    }

    fn wait_for_property(player: &Player, name: &CStr, expected: &str) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while player.property(name).as_deref() != Some(expected) {
            assert!(
                Instant::now() < deadline,
                "{name:?} never became {expected}"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Two seconds of uncompressed gray video, generated to avoid binary fixtures.
    fn synthetic_video() -> Vec<u8> {
        let mut video = b"YUV4MPEG2 W64 H64 F10:1 Ip A1:1 C420jpeg\n".to_vec();
        for _ in 0..20 {
            video.extend_from_slice(b"FRAME\n");
            video.resize(video.len() + 64 * 64 * 3 / 2, 128);
        }
        video
    }

    #[test]
    fn entries_older_than_the_latest_load_are_stale() {
        let correlation = Correlation::default();
        correlation.requested.set(3);
        assert!(!correlation.is_current(2));
        assert!(correlation.is_current(3));
        assert!(correlation.is_current(4)); // Expanded from a playlist file.
    }

    #[test]
    fn an_unidentified_load_makes_every_entry_stale() {
        let correlation = Correlation::default();
        correlation.request(Some(3)).unwrap();
        assert!(correlation.request(None).is_err());
        assert!(!correlation.is_current(3));
        assert!(!correlation.is_current(4));
        correlation.request(Some(5)).unwrap();
        assert!(correlation.is_current(5));
    }

    #[test]
    #[ignore = "requires libmpv; run with `cargo test -- --ignored`"]
    fn libmpv_discards_queued_events_of_replaced_files() {
        let directory = std::env::temp_dir().join(format!("rustfin events {}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        let video = directory.join("clip.y4m");
        let garbage = directory.join("garbage.mp4");
        let playlist = directory.join("list.m3u");
        fs::write(&video, synthetic_video()).unwrap();
        fs::write(&garbage, b"this is not media").unwrap();
        fs::write(&playlist, "#EXTM3U\nclip.y4m\n").unwrap();
        let player = Player::new(Output::Null).unwrap();
        // Long enough for mpv to queue the outcome before it is replaced.
        let settle = || std::thread::sleep(Duration::from_secs(1));

        player.load(&garbage).unwrap();
        settle();
        player.load(&video).unwrap();
        assert_eq!(wait_for_event(&player), Event::Loaded);

        player.load(&video).unwrap();
        settle();
        player.load(&garbage).unwrap();
        assert!(matches!(wait_for_event(&player), Event::Failed(_)));

        player.load(&playlist).unwrap();
        assert_eq!(wait_for_event(&player), Event::Loaded);
        drop(player);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    #[ignore = "requires libmpv; run with `cargo test -- --ignored`"]
    fn libmpv_plays_paths_with_spaces_reports_bad_files_and_shuts_down() {
        let directory = std::env::temp_dir().join(format!("rustfin test {}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        let video = directory.join("synthetic clip %s ${path}.y4m");
        let garbage = directory.join("not a video.mp4");
        fs::write(&video, synthetic_video()).unwrap();
        fs::write(&garbage, b"this is not media").unwrap();

        let mut player = Player::new(Output::Null).unwrap();
        player.set_wakeup(|| {});
        player.seek(10).unwrap(); // Nothing loaded yet.

        player.load(&video).unwrap();
        assert_eq!(wait_for_event(&player), Event::Loaded);
        player.toggle_pause().unwrap();
        assert_eq!(player.property(c"pause").as_deref(), Some("yes"));
        player.toggle_pause().unwrap();
        assert_eq!(player.property(c"pause").as_deref(), Some("no"));
        player.show_message("literal ${path}").unwrap();

        // The clip lasts two seconds, so a long seek reaches the end and stays there.
        player.seek(10).unwrap();
        wait_for_property(&player, c"eof-reached", "yes");
        player.toggle_pause().unwrap(); // Replays from the start.
        wait_for_property(&player, c"eof-reached", "no");
        assert_eq!(player.property(c"pause").as_deref(), Some("no"));

        player.load(&garbage).unwrap();
        assert!(matches!(wait_for_event(&player), Event::Failed(_)));

        player.load(&video).unwrap();
        assert_eq!(wait_for_event(&player), Event::Loaded);
        drop(player); // Must return while media is still playing.
        fs::remove_dir_all(directory).unwrap();
    }
}
