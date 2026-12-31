//! The native window, its input handling and the embedded player.

use crate::chooser;
use crate::player::mpv::{Event, Output, Player};
use rustfin::config::Theme;
use std::path::{Path, PathBuf};
use winit::{
    application::ApplicationHandler,
    event::{ElementState, KeyEvent, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy},
    keyboard::{Key, NamedKey},
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::{Window, WindowId},
};

const HINT: &str = "Press O or drop a file to play it";

enum UserEvent {
    Player,
    FileChosen(Result<Option<PathBuf>, String>),
}

#[derive(Debug, PartialEq, Eq)]
enum Action {
    TogglePause,
    Seek(i32),
    OpenFile,
    Quit,
}

fn action_for(key: &Key) -> Option<Action> {
    match key.as_ref() {
        Key::Named(NamedKey::Space) => Some(Action::TogglePause),
        Key::Named(NamedKey::ArrowLeft) => Some(Action::Seek(-10)),
        Key::Named(NamedKey::ArrowRight) => Some(Action::Seek(10)),
        Key::Named(NamedKey::Escape) => Some(Action::Quit),
        Key::Character("o" | "O") => Some(Action::OpenFile),
        Key::Character("q" | "Q") => Some(Action::Quit),
        _ => None,
    }
}

/// Turns a user-supplied path into an absolute one that names a readable file.
/// An absolute path can never be mistaken for a URL or protocol by libmpv.
fn resolve_file(path: &Path) -> Result<PathBuf, String> {
    let describe = |problem: String| format!("Cannot open {}: {problem}", path.display());
    let metadata = std::fs::metadata(path).map_err(|error| describe(error.to_string()))?;
    if !metadata.is_file() {
        return Err(describe("not a regular file".into()));
    }
    std::path::absolute(path).map_err(|error| describe(error.to_string()))
}

/// The theme to request for the window. `None` follows the system.
fn window_theme(theme: Theme) -> Option<winit::window::Theme> {
    match theme {
        Theme::System => None,
        Theme::Light => Some(winit::window::Theme::Light),
        Theme::Dark => Some(winit::window::Theme::Dark),
    }
}

pub fn run(file: Option<PathBuf>, theme: Theme) -> Result<(), Box<dyn std::error::Error>> {
    chooser::init_logging();
    let event_loop = EventLoop::<UserEvent>::with_user_event().build()?;
    let mut app = Rustfin {
        proxy: event_loop.create_proxy(),
        player: None,
        window: None,
        theme,
        pending_file: file,
        current_name: String::new(),
        choosing_file: false,
        startup_error: None,
    };
    event_loop.run_app(&mut app)?;
    match app.startup_error {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

struct Rustfin {
    proxy: EventLoopProxy<UserEvent>,
    // Declared before `window` so the player is always dropped first.
    player: Option<Player>,
    window: Option<Window>,
    theme: Theme,
    pending_file: Option<PathBuf>,
    current_name: String,
    choosing_file: bool,
    startup_error: Option<Box<dyn std::error::Error>>,
}

impl Rustfin {
    fn start(&mut self, event_loop: &ActiveEventLoop) -> Result<(), Box<dyn std::error::Error>> {
        let attributes = Window::default_attributes()
            .with_title("Rustfin")
            .with_theme(window_theme(self.theme));
        let window = event_loop.create_window(attributes)?;
        let id = match window.window_handle()?.as_raw() {
            RawWindowHandle::Xlib(handle) => handle.window as i64,
            RawWindowHandle::Xcb(handle) => i64::from(handle.window.get()),
            RawWindowHandle::Win32(handle) => handle.hwnd.get() as i64,
            _ => return Err("video playback is supported only on Linux (X11) and Windows".into()),
        };
        self.window = Some(window);

        let mut player = Player::new(Output::Window(id))?;
        let proxy = self.proxy.clone();
        player.set_wakeup(move || {
            // Fails only once the event loop has closed.
            let _ = proxy.send_event(UserEvent::Player);
        });
        self.player = Some(player);

        match self.pending_file.take() {
            Some(file) => self.open(&file),
            None => self.message(HINT),
        }
        Ok(())
    }

    fn open(&mut self, path: &Path) {
        let file = match resolve_file(path) {
            Ok(file) => file,
            Err(error) => return self.report(&error),
        };
        let Some(player) = &self.player else { return };
        if let Err(error) = player.load(&file) {
            return self.report(&error.to_string());
        }
        self.current_name = file
            .file_name()
            .unwrap_or(file.as_os_str())
            .to_string_lossy()
            .into_owned();
        // Replace any title and message left over from the previous file.
        self.set_title(&format!("Loading {}", self.current_name));
        self.message("");
    }

    fn set_title(&self, detail: &str) {
        if let Some(window) = &self.window {
            window.set_title(&format!("Rustfin - {detail}"));
        }
    }

    fn message(&self, message: &str) {
        if let Some(player) = &self.player
            && let Err(error) = player.show_message(message)
        {
            eprintln!("rustfin: {error}");
        }
    }

    /// Surfaces an error in the terminal, the title bar and over the video.
    fn report(&self, error: &str) {
        eprintln!("rustfin: {error}");
        self.set_title(error);
        self.message(error);
    }

    fn choose_file(&mut self) {
        if self.choosing_file {
            return;
        }
        self.choosing_file = true;
        let proxy = self.proxy.clone();
        let mut dialog = rfd::FileDialog::new().set_title("Open a video");
        // The handle must be read on this thread. zenity ignores the parent.
        if let Some(window) = &self.window {
            dialog = dialog.set_parent(window);
        }
        // A separate thread keeps playback and the window responsive.
        std::thread::spawn(move || {
            let _ = proxy.send_event(UserEvent::FileChosen(chooser::pick_file(dialog)));
        });
        // A dialog that fails to appear can look exactly like a cancelled one.
        if cfg!(target_os = "linux") {
            self.message("Opening the file chooser (needs a desktop portal or zenity)");
        }
    }

    fn perform(&mut self, action: Action, event_loop: &ActiveEventLoop) {
        let result = match (action, &self.player) {
            (Action::Quit, _) => return event_loop.exit(),
            (Action::OpenFile, _) => return self.choose_file(),
            (Action::TogglePause, Some(player)) => player.toggle_pause(),
            (Action::Seek(seconds), Some(player)) => player.seek(seconds),
            (_, None) => return,
        };
        if let Err(error) = result {
            self.report(&error.to_string());
        }
    }
}

impl ApplicationHandler<UserEvent> for Rustfin {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        if let Err(error) = self.start(event_loop) {
            self.startup_error = Some(error);
            event_loop.exit();
        }
    }

    fn user_event(&mut self, _: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::Player => {
                while let Some(event) = self.player.as_ref().and_then(Player::poll_event) {
                    match event {
                        Event::Loaded => self.set_title(&self.current_name),
                        Event::Failed(reason) => {
                            self.report(&format!("Cannot play {}: {reason}", self.current_name))
                        }
                    }
                }
            }
            UserEvent::FileChosen(result) => {
                self.choosing_file = false;
                // Remove the "Opening the file chooser" message.
                self.message(if self.current_name.is_empty() {
                    HINT
                } else {
                    ""
                });
                match result {
                    Ok(Some(file)) => self.open(&file),
                    Ok(None) => {}
                    Err(error) => self.report(&error),
                }
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::DroppedFile(file) => self.open(&file),
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        logical_key,
                        state: ElementState::Pressed,
                        repeat,
                        ..
                    },
                is_synthetic: false,
                ..
            } => {
                if let Some(action) = action_for(&logical_key)
                    && (!repeat || matches!(action, Action::Seek(_)))
                {
                    self.perform(action, event_loop);
                }
            }
            _ => {}
        }
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        // Release the render surface while the window still exists.
        self.player = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_theme_sets_the_window_theme() {
        use winit::window::Theme as WindowTheme;
        assert_eq!(window_theme(Theme::System), None);
        assert_eq!(window_theme(Theme::Light), Some(WindowTheme::Light));
        assert_eq!(window_theme(Theme::Dark), Some(WindowTheme::Dark));
    }

    #[test]
    fn keys_map_to_playback_actions() {
        assert_eq!(
            action_for(&Key::Named(NamedKey::Space)),
            Some(Action::TogglePause)
        );
        assert_eq!(
            action_for(&Key::Named(NamedKey::ArrowLeft)),
            Some(Action::Seek(-10))
        );
        assert_eq!(
            action_for(&Key::Character("O".into())),
            Some(Action::OpenFile)
        );
        assert_eq!(action_for(&Key::Character("q".into())), Some(Action::Quit));
        assert_eq!(action_for(&Key::Character("x".into())), None);
    }

    #[test]
    fn resolves_existing_files_to_absolute_paths() {
        let file = resolve_file(Path::new("Cargo.toml")).unwrap();
        assert!(file.is_absolute());
    }

    #[test]
    fn rejects_missing_files_directories_and_urls() {
        for path in ["no such file.mp4", ".", "https://example.invalid/video.mp4"] {
            let error = resolve_file(Path::new(path)).unwrap_err();
            assert!(error.starts_with("Cannot open"), "{error}");
        }
    }
}
