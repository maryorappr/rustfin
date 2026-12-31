//! Real libmpv players, opened and closed mid-playback.
//!
//! The README lists the commands that run these tests.
#![cfg(any(windows, target_os = "linux"))]

use std::any::Any;
use std::ffi::CStr;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use rustfin::player::mpv::{Event, Output, Player};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::raw_window_handle::HasWindowHandle;
use winit::window::{Window, WindowId};

const TIMEOUT: Duration = Duration::from_secs(20);
const POLL: Duration = Duration::from_millis(10);
/// Differs in shape from the initial window, so the picture must be refitted.
const RESIZED: PhysicalSize<u32> = PhysicalSize::new(900, 300);

/// One minute of silent, square video, so that no test reaches its end.
/// Removed when the test ends.
struct Clip(PathBuf);

impl Clip {
    fn new(name: &str) -> Self {
        let mut video = b"YUV4MPEG2 W64 H64 F10:1 Ip A1:1 C420jpeg\n".to_vec();
        for _ in 0..600 {
            video.extend_from_slice(b"FRAME\n");
            video.resize(video.len() + 64 * 64 * 3 / 2, 128);
        }
        // Unique, so that another test run cannot hold this one's file open.
        let name = format!("{}-{name}", std::process::id());
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        fs::write(&path, video).unwrap();
        Self(path)
    }

    /// Whether any handle to the file is still open.
    #[cfg(windows)]
    fn is_open(&self) -> bool {
        use std::os::windows::fs::OpenOptionsExt;
        // Asking for exclusive access fails while another handle exists.
        fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&self.0)
            .is_err()
    }

    /// Whether this process still has the file open.
    #[cfg(target_os = "linux")]
    fn is_open(&self) -> bool {
        fs::read_dir("/proc/self/fd")
            .unwrap()
            .filter_map(|entry| fs::read_link(entry.ok()?.path()).ok())
            .any(|target| target == self.0)
    }
}

impl Drop for Clip {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Starts the clip. The returned reference dies with the wakeup callback.
fn play(output: Output, clip: &Clip) -> (Player, Weak<()>) {
    let mut player = Player::new(output).unwrap();
    let token = Arc::new(());
    let callback = Arc::downgrade(&token);
    player.set_wakeup(move || {
        let _held = &token;
    });
    player.load(&clip.0).unwrap();
    (player, callback)
}

/// Drops a playing player and checks that it let go of its callback and file.
fn close(player: Player, callback: &Weak<()>, clip: &Clip) {
    assert_eq!(player.property(c"eof-reached").as_deref(), Some("no"));
    assert!(callback.upgrade().is_some());
    assert!(clip.is_open());

    drop(player);

    assert!(
        callback.upgrade().is_none(),
        "the callback was not released"
    );
    // On Windows a virus scanner may briefly hold the file, but a leaked player
    // never lets go. Elsewhere only this process's own handles are checked.
    let grace = Duration::from_secs(if cfg!(windows) { 2 } else { 0 });
    let deadline = Instant::now() + grace;
    while clip.is_open() {
        assert!(Instant::now() < deadline, "the video file is still open");
        std::thread::sleep(POLL);
    }
}

#[test]
#[ignore = "requires libmpv; see \"Development checks\" in the README"]
fn drop_releases_player() {
    let clip = Clip::new("drop_releases_player.y4m");
    let (player, callback) = play(Output::Null, &clip);
    let deadline = Instant::now() + TIMEOUT;
    loop {
        match player.poll_event() {
            Some(event) => break assert_eq!(event, Event::Loaded),
            None => assert!(Instant::now() < deadline, "the clip never loaded"),
        }
        std::thread::sleep(POLL);
    }
    // Loading alone does not mean that frames are being played.
    let position = || player.property(c"time-pos")?.parse::<f64>().ok();
    let mut start = None;
    loop {
        match (start, position()) {
            (Some(start), Some(now)) if now > start => break,
            (None, first) => start = first,
            _ => {}
        }
        assert!(Instant::now() < deadline, "playback never advanced");
        std::thread::sleep(POLL);
    }
    close(player, &callback, &clip);
}

/// A window with a player in it, as the application creates them.
struct View {
    // Declared before `window` so the player is dropped first if a check panics.
    player: Player,
    callback: Weak<()>,
    window: Window,
    opened: Instant,
    loaded: bool,
}

impl View {
    fn open(event_loop: &ActiveEventLoop, clip: &Clip) -> Self {
        let window = event_loop
            .create_window(Window::default_attributes().with_title("Rustfin test"))
            .unwrap();
        let output = Output::embedded(window.window_handle().unwrap().as_raw()).unwrap();
        let (player, callback) = play(output, clip);
        Self {
            player,
            callback,
            window,
            opened: Instant::now(),
            loaded: false,
        }
    }

    fn number(&self, property: &CStr) -> Option<i64> {
        self.player.property(property)?.parse().ok()
    }

    /// Whether the video surface fills the window and the picture is still square.
    fn is_fitted(&self) -> Option<bool> {
        let window = self.window.inner_size();
        let width = self.number(c"osd-dimensions/w")?;
        let height = self.number(c"osd-dimensions/h")?;
        let picture_width =
            width - self.number(c"osd-dimensions/ml")? - self.number(c"osd-dimensions/mr")?;
        let picture_height =
            height - self.number(c"osd-dimensions/mt")? - self.number(c"osd-dimensions/mb")?;
        Some(
            self.player.property(c"vo-configured")? == "yes"
                && (width, height) == (window.width.into(), window.height.into())
                && (picture_width - picture_height).abs() <= 2
                && (picture_height - width.min(height)).abs() <= 2,
        )
    }
}

/// Opens a window, plays, resizes it and closes it, 20 times over.
struct Cycles {
    view: Option<View>,
    clip: Clip,
    completed: u32,
    failure: Option<Box<dyn Any + Send>>,
}

impl ApplicationHandler for Cycles {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.view.is_none() {
            self.view = Some(View::open(event_loop, &self.clip));
        }
    }

    fn window_event(&mut self, _: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        // As the application does.
        if let WindowEvent::Resized(_) = event
            && let Some(view) = &self.view
            && view.window.id() == id
        {
            view.player.fit_surface();
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        event_loop.set_control_flow(ControlFlow::wait_duration(POLL));
        // On Windows, winit holds a panic from here until the next window message,
        // which may never come. Stop the loop and let the test raise it instead.
        if let Err(failure) = catch_unwind(AssertUnwindSafe(|| self.step(event_loop))) {
            self.failure = Some(failure);
            event_loop.exit();
        }
    }
}

impl Cycles {
    fn step(&mut self, event_loop: &ActiveEventLoop) {
        let Some(view) = &mut self.view else { return };
        assert!(
            view.opened.elapsed() < TIMEOUT,
            "cycle {}: loaded={}, window={:?}, surface={:?}",
            self.completed + 1,
            view.loaded,
            view.window.inner_size(),
            view.player.property(c"osd-dimensions"),
        );
        while let Some(event) = view.player.poll_event() {
            assert_eq!(event, Event::Loaded);
            view.loaded = true;
        }
        if !view.loaded || view.is_fitted() != Some(true) {
            return;
        }
        // Fitted at the initial size, so resize. Desktop tools that arrange new
        // windows can override a request, so repeat it until it holds.
        if view.window.inner_size() != RESIZED {
            let _ = view.window.request_inner_size(RESIZED);
            return;
        }

        let view = self.view.take().unwrap();
        close(view.player, &view.callback, &self.clip);
        drop(view.window);
        self.completed += 1;
        if self.completed == 20 {
            event_loop.exit();
        } else {
            self.view = Some(View::open(event_loop, &self.clip));
        }
    }
}

#[test]
#[ignore = "requires libmpv and a display; see \"Development checks\" in the README"]
fn repeated_open_close() {
    let mut builder = EventLoop::builder();
    // Tests do not run on the main thread.
    #[cfg(windows)]
    winit::platform::windows::EventLoopBuilderExtWindows::with_any_thread(&mut builder, true);
    #[cfg(target_os = "linux")]
    winit::platform::x11::EventLoopBuilderExtX11::with_any_thread(&mut builder, true);
    let mut cycles = Cycles {
        view: None,
        clip: Clip::new("repeated_open_close.y4m"),
        completed: 0,
        failure: None,
    };
    builder.build().unwrap().run_app(&mut cycles).unwrap();
    if let Some(failure) = cycles.failure.take() {
        resume_unwind(failure);
    }
    assert_eq!(cycles.completed, 20);
}
