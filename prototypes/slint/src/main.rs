mod gl_state;
mod mpv;

use slint::{ComponentHandle, RenderingState};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

slint::slint! {
    #[edition = "1.19"]
    import { Button } from "std-widgets.slint";

    export component VideoWindow inherits Window {
        title: "Slint + libmpv prototype";
        preferred-width: 960px;
        preferred-height: 540px;
        min-width: 400px;
        min-height: 240px;
        background: #000000;
        forward-focus: play;
        in property <string> file-name;
        in property <string> elapsed: "00:00";
        in property <bool> paused: false;
        callback toggle-pause();
        callback toggle-fullscreen();
        callback leave-fullscreen();

        // Keys the focused button does not use bubble up to this scope.
        FocusScope {
            focus-on-tab-navigation: false;
            key-pressed(event) => {
                if (event.text == Key.F11 || event.text == "f" || event.text == "F") {
                    if (!event.repeat) { root.toggle-fullscreen(); }
                    return accept;
                }
                if (event.text == Key.Escape) {
                    root.leave-fullscreen();
                    return accept;
                }
                return reject;
            }

            // Colours are #rrggbbaa: a translucent panel over the picture.
            Rectangle {
                x: 12px;
                y: 12px;
                width: min(parent.width - 24px, 440px);
                height: 42px;
                background: #111923bb;
                border-radius: 6px;
                HorizontalLayout {
                    padding-left: 10px;
                    padding-right: 10px;
                    spacing: 12px;
                    Text {
                        text: root.file-name;
                        color: white;
                        vertical-alignment: center;
                        overflow: elide;
                        horizontal-stretch: 1;
                    }
                    Text {
                        text: root.elapsed;
                        color: white;
                        vertical-alignment: center;
                    }
                }
            }
            Rectangle {
                x: 12px;
                y: parent.height - 58px;
                width: 244px;
                height: 46px;
                background: #111923bb;
                border-radius: 6px;
                HorizontalLayout {
                    padding: 5px;
                    spacing: 5px;
                    play := Button { text: root.paused ? "Play" : "Pause"; clicked => { root.toggle-pause(); } }
                    Button { text: "Fullscreen"; clicked => { root.toggle-fullscreen(); } }
                }
            }
        }
    }
}

thread_local! {
    static UI: RefCell<Option<slint::Weak<VideoWindow>>> = const { RefCell::new(None) };
    static PLAYER: RefCell<Option<Rc<RefCell<mpv::Player>>>> = const { RefCell::new(None) };
}

fn redraw() {
    UI.with(|slot| {
        if let Some(window) = slot.borrow().as_ref().and_then(slint::Weak::upgrade) {
            window.window().request_redraw();
        }
    });
}

fn receive_events() {
    PLAYER.with(|slot| {
        UI.with(|ui| {
            let Some(window) = ui.borrow().as_ref().and_then(slint::Weak::upgrade) else {
                return;
            };
            if let Some(player) = slot.borrow().as_ref() {
                player.borrow_mut().events(|event| match event {
                    mpv::Event::Paused(paused) => {
                        eprintln!("pause: {paused}");
                        window.set_paused(paused);
                    }
                    mpv::Event::Time(seconds) => {
                        if seconds.is_finite() && seconds >= 0.0 {
                            let total = seconds as u64;
                            window
                                .set_elapsed(format!("{:02}:{:02}", total / 60, total % 60).into());
                        }
                    }
                    mpv::Event::Decoder(value) => eprintln!("hwdec-current: {value}"),
                    mpv::Event::Failure(error) => eprintln!("libmpv: {error}"),
                });
            }
        });
    });
}

type Outcome<T> = Result<T, Box<dyn std::error::Error>>;

fn video_path() -> Outcome<PathBuf> {
    const USAGE: &str = "usage: slint-prototype.exe <local-video-file>";
    let mut args = std::env::args_os().skip(1);
    let path = PathBuf::from(
        args.next()
            .ok_or_else(|| format!("missing argument; {USAGE}"))?,
    );
    if args.next().is_some() {
        return Err(format!("too many arguments; {USAGE}").into());
    }
    if !path.is_file() {
        return Err(format!("file not found: {}", path.display()).into());
    }
    Ok(std::path::absolute(path)?)
}

fn run() -> Outcome<()> {
    let path = video_path()?;
    slint::BackendSelector::new().require_opengl().select()?;
    let ui = VideoWindow::new()?;
    ui.set_file_name(
        path.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
            .into(),
    );
    UI.with(|slot| *slot.borrow_mut() = Some(ui.as_weak()));

    let event_pending = Arc::new(AtomicBool::new(false));
    let frame_pending = Arc::new(AtomicBool::new(false));
    let player = Rc::new(RefCell::new(mpv::Player::new(
        {
            let pending = Arc::clone(&event_pending);
            move || mpv::queue_ui(&pending, receive_events)
        },
        {
            let pending = Arc::clone(&frame_pending);
            move || mpv::queue_ui(&pending, redraw)
        },
    )?));
    PLAYER.with(|slot| *slot.borrow_mut() = Some(Rc::clone(&player)));
    let outcome = play(&ui, &player, &path);

    // Every path after the player exists ends here. Dropping the window makes
    // Slint send RenderingTeardown, which frees the render context; only then
    // may the last reference to the player go.
    let _ = ui.hide();
    drop(ui);
    UI.with(|slot| *slot.borrow_mut() = None);
    PLAYER.with(|slot| *slot.borrow_mut() = None);
    drop(player);
    outcome
}

fn play(ui: &VideoWindow, player: &Rc<RefCell<mpv::Player>>, path: &Path) -> Outcome<()> {
    let toggle = Rc::clone(player);
    ui.on_toggle_pause(move || {
        if let Err(error) = toggle.borrow().toggle_pause() {
            eprintln!("{error}");
        }
    });
    let weak = ui.as_weak();
    ui.on_toggle_fullscreen(move || {
        if let Some(window) = weak.upgrade() {
            let win = window.window();
            win.set_fullscreen(!win.is_fullscreen());
        }
    });
    let weak = ui.as_weak();
    ui.on_leave_fullscreen(move || {
        if let Some(window) = weak.upgrade() {
            window.window().set_fullscreen(false);
        }
    });
    let weak = ui.as_weak();
    let rendering_player = Rc::clone(player);
    let path = path.to_owned();
    let startup_error = Rc::new(RefCell::new(None));
    let report = Rc::clone(&startup_error);
    let mut gl = None;
    ui.window().set_rendering_notifier(move |state, api| {
        match state {
            RenderingState::RenderingSetup => {
                let result = gl_state::Functions::load(api)
                    .and_then(|functions| {
                        let _state = gl_state::Saved::capture(gl.insert(functions));
                        rendering_player.borrow_mut().create_renderer(api)
                    })
                    // vo=libmpv fails if a file opens before this context exists.
                    .and_then(|()| rendering_player.borrow().load(&path));
                if let Err(error) = result {
                    *report.borrow_mut() = Some(error);
                    let _ = slint::quit_event_loop();
                }
            }
            RenderingState::BeforeRendering => {
                if let (Some(window), Some(gl)) = (weak.upgrade(), &gl) {
                    let size = window.window().size();
                    let _state = gl_state::Saved::capture(gl);
                    if let Err(error) = rendering_player.borrow().draw(size.width, size.height) {
                        eprintln!("libmpv: {error}");
                    }
                }
            }
            RenderingState::RenderingTeardown => {
                // Free the context even if the GL functions were never loaded.
                let gl = gl.take();
                let _state = gl.as_ref().map(gl_state::Saved::capture);
                rendering_player.borrow_mut().teardown();
            }
            _ => {}
        }
    })?;
    ui.show()?;
    slint::run_event_loop()?;
    match startup_error.take() {
        Some(error) => Err(error.into()),
        None => Ok(()),
    }
}

fn main() {
    if let Err(error) = run() {
        eprintln!("slint prototype: {error}");
        std::process::exit(1);
    }
}
