//! GPUI + libmpv prototype. mpv renders each new frame through its software
//! render API into a BGRA buffer, which is shown as a GPUI image beneath the
//! Play/Pause and Fullscreen controls.
#![windows_subsystem = "windows"]

mod mpv;

use async_channel::{Receiver, Sender};
use gpui::{
    App, Bounds, ClickEvent, Context, FocusHandle, ImageSource, KeyDownEvent, ObjectFit, Render,
    RenderImage, Role, SharedString, TitlebarOptions, Window, WindowBounds, WindowOptions, div,
    img, prelude::*, px, rgb, rgba, size,
};
use gpui_platform::application;
use image::{Frame, RgbaImage};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

/// Work items sent from mpv's threads and the UI to the GPUI view.
#[derive(Clone, Copy)]
enum Wake {
    /// mpv has property or end-file events waiting.
    Events,
    /// mpv reports a new video frame.
    Frame,
    /// The video area changed size, so the current frame must be redrawn.
    Resize,
}

/// One queued wake per kind. Clearing its flag when received allows a new
/// wake while the previous one is handled, without losing Events or Resize.
const WAKE_CAPACITY: usize = 3;

#[derive(Clone)]
struct WakeQueue {
    sender: Sender<Wake>,
    pending: Arc<[AtomicBool; WAKE_CAPACITY]>,
}

impl WakeQueue {
    fn send(&self, kind: Wake) {
        let index = match kind {
            Wake::Events => 0,
            Wake::Frame => 1,
            Wake::Resize => 2,
        };
        if !self.pending[index].swap(true, Ordering::AcqRel) && self.sender.try_send(kind).is_err()
        {
            self.pending[index].store(false, Ordering::Release);
        }
    }

    fn received(&self, kind: Wake) {
        let index = match kind {
            Wake::Events => 0,
            Wake::Frame => 1,
            Wake::Resize => 2,
        };
        self.pending[index].store(false, Ordering::Release);
    }
}

struct VideoView {
    file_name: SharedString,
    elapsed: SharedString,
    paused: bool,
    player: Rc<RefCell<Option<mpv::Player>>>,
    wake: WakeQueue,
    frame: Option<Arc<RenderImage>>,
    /// Whether render() has painted `frame`. Only painted frames can be in the sprite atlas.
    frame_painted: bool,
    /// Painted frames that were replaced; released from the sprite atlas during the next render.
    retired: Vec<Arc<RenderImage>>,
    /// Physical pixel size of the video area.
    video_size: (u32, u32),
    play_focus: FocusHandle,
    fullscreen_focus: FocusHandle,
}

impl VideoView {
    fn new(
        cx: &mut Context<Self>,
        player: Rc<RefCell<Option<mpv::Player>>>,
        wake: WakeQueue,
        file_name: String,
    ) -> Self {
        Self {
            file_name: file_name.into(),
            elapsed: "00:00".into(),
            paused: false,
            player,
            wake,
            frame: None,
            frame_painted: false,
            retired: Vec::new(),
            video_size: (0, 0),
            play_focus: cx.focus_handle().tab_stop(true),
            fullscreen_focus: cx.focus_handle().tab_stop(true),
        }
    }

    fn on_wake(&mut self, wake: Wake, cx: &mut Context<Self>) {
        match wake {
            Wake::Events => self.receive_events(cx),
            Wake::Frame => self.draw(false, cx),
            Wake::Resize => self.draw(true, cx),
        }
    }

    fn receive_events(&mut self, cx: &mut Context<Self>) {
        let mut events = Vec::new();
        if let Some(player) = self.player.borrow_mut().as_mut() {
            player.events(|event| events.push(event));
        }
        for event in events {
            match event {
                mpv::Event::Paused(paused) => {
                    eprintln!("pause: {paused}");
                    self.paused = paused;
                    cx.notify();
                }
                mpv::Event::Time(seconds) => {
                    if seconds.is_finite() && seconds >= 0.0 {
                        let total = seconds as u64;
                        let text = format!("{:02}:{:02}", total / 60, total % 60);
                        // Time-pos changes several times a second; redraw only when the text changes.
                        if text.as_str() != &*self.elapsed {
                            self.elapsed = text.into();
                            cx.notify();
                        }
                    }
                }
                mpv::Event::Decoder(value) => eprintln!("hwdec-current: {value}"),
                mpv::Event::Failure(error) => eprintln!("libmpv: {error}"),
            }
        }
    }

    /// Renders mpv's current frame at the video area's physical size and
    /// replaces the image shown. Renders nothing when mpv has no new frame and
    /// `force` is false.
    fn draw(&mut self, force: bool, cx: &mut Context<Self>) {
        let (width, height) = self.video_size;
        let result = match self.player.borrow().as_ref() {
            Some(player) => player.draw(width, height, force),
            None => return,
        };
        match result {
            Ok(Some(pixels)) => {
                let Some(buffer) = RgbaImage::from_raw(width, height, pixels) else {
                    eprintln!("libmpv: frame buffer size mismatch");
                    return;
                };
                let image = Arc::new(RenderImage::new([Frame::new(buffer)]));
                // GPUI does not render while minimised, so frames can be replaced
                // without render() running. An unpainted frame was never in the
                // sprite atlas and is freed here; only painted ones are queued.
                if let Some(previous) = self.frame.replace(image)
                    && self.frame_painted
                {
                    self.retired.push(previous);
                }
                self.frame_painted = false;
                cx.notify();
            }
            Ok(None) => {}
            Err(error) => eprintln!("libmpv: {error}"),
        }
    }

    fn toggle_pause(&self) {
        if let Some(player) = self.player.borrow().as_ref()
            && let Err(error) = player.toggle_pause()
        {
            eprintln!("{error}");
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let modifiers = event.keystroke.modifiers;
        let plain = !(modifiers.control || modifiers.alt || modifiers.platform);
        match event.keystroke.key.as_str() {
            "f" | "f11" if plain => {
                if !event.is_held {
                    toggle_fullscreen(window);
                }
                cx.stop_propagation();
            }
            "escape" => {
                if window.is_fullscreen() {
                    window.toggle_fullscreen();
                }
                cx.stop_propagation();
            }
            "tab" => {
                if modifiers.shift {
                    window.focus_prev(cx);
                } else {
                    window.focus_next(cx);
                }
                cx.stop_propagation();
            }
            _ => {}
        }
    }
}

fn toggle_fullscreen(window: &Window) {
    window.toggle_fullscreen();
}

impl Render for VideoView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        for image in self.retired.drain(..) {
            if let Err(error) = window.drop_image(image) {
                eprintln!("libmpv: release frame: {error}");
            }
        }
        let viewport = window.viewport_size();
        let scale = window.scale_factor();
        let physical = (
            (viewport.width.as_f32() * scale).round().max(0.0) as u32,
            (viewport.height.as_f32() * scale).round().max(0.0) as u32,
        );
        if physical != self.video_size {
            self.video_size = physical;
            // Never draws from render itself; the handler does the mpv calls.
            self.wake.send(Wake::Resize);
        }

        self.frame_painted = self.frame.is_some();
        let play_label = if self.paused { "Play" } else { "Pause" };
        let play_focused = self.play_focus.is_focused(window);
        let fullscreen_focused = self.fullscreen_focus.is_focused(window);
        let white = rgb(0xffffff);
        let panel = rgba(0x111923bb);

        let mut root = div()
            .id("root")
            .relative()
            .size_full()
            .bg(rgb(0x000000))
            .on_key_down(cx.listener(Self::on_key));
        if let Some(frame) = &self.frame {
            root = root.child(
                img(ImageSource::Render(Arc::clone(frame)))
                    .size_full()
                    .object_fit(ObjectFit::Fill),
            );
        }
        root.child(
            div()
                .absolute()
                .top(px(12.))
                .left(px(12.))
                .right(px(12.))
                .max_w(px(440.))
                .h(px(42.))
                .px(px(10.))
                .flex()
                .items_center()
                .gap(px(12.))
                .rounded(px(6.))
                .bg(panel)
                .child(
                    div()
                        .id("file-name")
                        .role(Role::Label)
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_color(white)
                        .child(self.file_name.clone()),
                )
                .child(
                    div()
                        .id("elapsed")
                        .role(Role::Label)
                        .text_color(white)
                        .child(self.elapsed.clone()),
                ),
        )
        .child(
            div()
                .absolute()
                .bottom(px(12.))
                .left(px(12.))
                .w(px(244.))
                .h(px(46.))
                .p(px(5.))
                .flex()
                .gap(px(5.))
                .rounded(px(6.))
                .bg(panel)
                .child(
                    div()
                        .id("play-pause")
                        .role(Role::Button)
                        .aria_label(play_label)
                        .track_focus(&self.play_focus)
                        .tab_stop(true)
                        .flex_1()
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(4.))
                        .bg(rgb(0x3a4350))
                        .text_color(white)
                        .when(play_focused, |button| {
                            button.border_2().border_color(rgb(0x7fb0ff))
                        })
                        .on_click(cx.listener(|this, _: &ClickEvent, _, _| this.toggle_pause()))
                        .child(play_label),
                )
                .child(
                    div()
                        .id("fullscreen")
                        .role(Role::Button)
                        .aria_label("Fullscreen")
                        .track_focus(&self.fullscreen_focus)
                        .tab_stop(true)
                        .flex_1()
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(4.))
                        .bg(rgb(0x3a4350))
                        .text_color(white)
                        .when(fullscreen_focused, |button| {
                            button.border_2().border_color(rgb(0x7fb0ff))
                        })
                        .on_click(cx.listener(|_, _: &ClickEvent, window, _| {
                            toggle_fullscreen(window);
                        }))
                        .child("Fullscreen"),
                ),
        )
    }
}

/// Receives wake-ups on the UI thread and applies them to the view until it is gone.
fn spawn_wake_loop(
    cx: &mut App,
    view: &gpui::Entity<VideoView>,
    wake_rx: Receiver<Wake>,
    wake_queue: WakeQueue,
) {
    let weak = view.downgrade();
    cx.spawn(async move |cx| {
        while let Ok(wake) = wake_rx.recv().await {
            wake_queue.received(wake);
            if weak.update(cx, |view, cx| view.on_wake(wake, cx)).is_err() {
                break;
            }
        }
    })
    .detach();
}

type Outcome<T> = Result<T, String>;

fn video_path() -> Outcome<PathBuf> {
    const USAGE: &str = "usage: gpui-prototype.exe <local-video-file>";
    let mut args = std::env::args_os().skip(1);
    let path = PathBuf::from(
        args.next()
            .ok_or_else(|| format!("missing argument; {USAGE}"))?,
    );
    if args.next().is_some() {
        return Err(format!("too many arguments; {USAGE}"));
    }
    if !path.is_file() {
        return Err(format!("file not found: {}", path.display()));
    }
    std::path::absolute(path).map_err(|e| e.to_string())
}

fn run() -> Outcome<()> {
    let path = video_path()?;
    let file_name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();

    let (wake_tx, wake_rx) = async_channel::bounded(WAKE_CAPACITY);
    let wake_queue = WakeQueue {
        sender: wake_tx,
        pending: Arc::new(std::array::from_fn(|_| AtomicBool::new(false))),
    };
    // mpv callbacks only signal the bounded queue; they never touch mpv or GPUI.
    let events_tx = wake_queue.clone();
    let frame_tx = wake_queue.clone();
    let mut player = mpv::Player::new(
        move || events_tx.send(Wake::Events),
        move || frame_tx.send(Wake::Frame),
    )?;
    // Create the render context and set up the file before the window exists, so
    // startup failures exit with code 1 before any window opens.
    player.create_renderer()?;
    player.load(&path)?;
    let player = Rc::new(RefCell::new(Some(player)));
    let app_player = Rc::clone(&player);
    let (startup_tx, startup_rx) = std::sync::mpsc::sync_channel(1);

    application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(960.), px(540.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(400.), px(240.))),
            titlebar: Some(TitlebarOptions {
                title: Some("GPUI + libmpv prototype".into()),
                ..Default::default()
            }),
            // The defaults cap inactive and low-power windows at about 30 fps.
            inactive_frame_interval: None,
            low_power_frame_interval: None,
            ..Default::default()
        };
        cx.spawn(async move |cx| {
            let result = cx
                .update(|cx| {
                    cx.open_window(options, move |window, cx| {
                        let view = cx.new(|cx| {
                            VideoView::new(cx, app_player, wake_queue.clone(), file_name)
                        });
                        let focus = view.read(cx).play_focus.clone();
                        window.focus(&focus, cx);
                        spawn_wake_loop(cx, &view, wake_rx, wake_queue);
                        view
                    })
                })
                .await;
            let failed = result.is_err();
            let _ = startup_tx.send(result.map(|_| ()).map_err(|error| error.to_string()));
            if failed {
                cx.update(|cx| cx.quit());
            } else {
                cx.update(|cx| cx.activate(true));
            }
        })
        .detach();
    });

    // Dropping Player frees the render context before terminating the mpv handle.
    drop(player.borrow_mut().take());
    startup_rx
        .recv()
        .map_err(|error| format!("open window: {error}"))?
        .map_err(|error| format!("open window: {error}"))
}

fn main() {
    if let Err(error) = run() {
        eprintln!("gpui prototype: {error}");
        std::process::exit(1);
    }
}
