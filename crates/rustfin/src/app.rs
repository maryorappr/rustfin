//! The native window, its input handling and the embedded player.

use crate::chooser;
use rustfin::config::Theme;
use rustfin::player::mpv::{Event, Output, Player, SpeedStep};
use std::path::{Path, PathBuf};
use winit::{
    application::ApplicationHandler,
    event::{ElementState, KeyEvent, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy},
    keyboard::{Key, NamedKey},
    raw_window_handle::HasWindowHandle,
    window::{Fullscreen, Window, WindowId},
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
    AdjustVolume(i32),
    ToggleMute,
    AdjustSpeed(SpeedStep),
    ResetSpeed,
    OpenFile,
    EnterFullscreen,
    LeaveFullscreen,
    Quit,
}

/// The action for a key press. Seeking and volume adjustment repeat while a
/// key is held; holding Escape in fullscreen cannot go on to quit.
fn action_for(key: &Key, repeat: bool, fullscreen: bool) -> Option<Action> {
    let action = match key.as_ref() {
        Key::Named(NamedKey::Space) => Action::TogglePause,
        Key::Named(NamedKey::ArrowLeft) => Action::Seek(-10),
        Key::Named(NamedKey::ArrowRight) => Action::Seek(10),
        Key::Named(NamedKey::ArrowUp) => Action::AdjustVolume(5),
        Key::Named(NamedKey::ArrowDown) => Action::AdjustVolume(-5),
        Key::Named(NamedKey::Backspace) => Action::ResetSpeed,
        Key::Character("m" | "M") => Action::ToggleMute,
        Key::Character("[") => Action::AdjustSpeed(SpeedStep::Down),
        Key::Character("]") => Action::AdjustSpeed(SpeedStep::Up),
        Key::Named(NamedKey::F11 | NamedKey::Escape) | Key::Character("f" | "F") if fullscreen => {
            Action::LeaveFullscreen
        }
        Key::Named(NamedKey::F11) | Key::Character("f" | "F") => Action::EnterFullscreen,
        Key::Named(NamedKey::Escape) => Action::Quit,
        Key::Character("o" | "O") => Action::OpenFile,
        Key::Character("q" | "Q") => Action::Quit,
        _ => return None,
    };
    (!repeat || matches!(action, Action::Seek(_) | Action::AdjustVolume(_))).then_some(action)
}

/// Whether the window may be fullscreen. Only a video may fill the screen, not
/// the idle window. A file that is still loading counts as media, so this is
/// checked again if loading fails.
fn fullscreen_allowed(wanted: bool, has_media: bool) -> bool {
    wanted && has_media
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
        let output = Output::embedded(window.window_handle()?.as_raw())?;
        self.window = Some(window);

        let mut player = Player::new(output)?;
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

    fn is_fullscreen(&self) -> bool {
        self.window
            .as_ref()
            .is_some_and(|window| window.fullscreen().is_some())
    }

    /// Fills the current monitor, or restores the previous window. The window
    /// system remembers the size, position and maximized state.
    fn set_fullscreen(&self, fullscreen: bool) {
        if let Some(window) = &self.window {
            window.set_fullscreen(fullscreen.then_some(Fullscreen::Borderless(None)));
        }
    }

    fn has_media(&self) -> bool {
        self.player.as_ref().is_some_and(Player::has_media)
    }

    /// Reports a file that could not be played. Leaves fullscreen unless another
    /// video is still active.
    fn playback_failed(&self, reason: &str) {
        self.report(&format!("Cannot play {}: {reason}", self.current_name));
        let fullscreen = self.is_fullscreen();
        if fullscreen && !fullscreen_allowed(fullscreen, self.has_media()) {
            self.set_fullscreen(false);
        }
    }

    fn perform(&mut self, action: Action, event_loop: &ActiveEventLoop) {
        let result = match (action, &self.player) {
            (Action::Quit, _) => return event_loop.exit(),
            (Action::OpenFile, _) => return self.choose_file(),
            (Action::LeaveFullscreen, _) => return self.set_fullscreen(false),
            (Action::EnterFullscreen, _) => {
                if fullscreen_allowed(true, self.has_media()) {
                    self.set_fullscreen(true);
                }
                return;
            }
            (Action::TogglePause, Some(player)) => player.toggle_pause(),
            (Action::Seek(seconds), Some(player)) => player.seek(seconds),
            (Action::AdjustVolume(points), Some(player)) => player.adjust_volume(points),
            (Action::ToggleMute, Some(player)) => player.toggle_mute(),
            (Action::AdjustSpeed(step), Some(player)) => player.adjust_speed(step),
            (Action::ResetSpeed, Some(player)) => player.reset_speed(),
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
                        Event::Failed(reason) => self.playback_failed(&reason),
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
            WindowEvent::Resized(_) => {
                if let Some(player) = &self.player {
                    player.fit_surface();
                }
            }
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
                if let Some(action) = action_for(&logical_key, repeat, self.is_fullscreen()) {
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

    fn named(key: NamedKey) -> Key {
        Key::Named(key)
    }

    fn character(key: &str) -> Key {
        Key::Character(key.into())
    }

    #[test]
    fn keys_map_to_playback_actions() {
        for (key, action) in [
            (named(NamedKey::Space), Some(Action::TogglePause)),
            (named(NamedKey::ArrowLeft), Some(Action::Seek(-10))),
            (named(NamedKey::ArrowRight), Some(Action::Seek(10))),
            (named(NamedKey::ArrowUp), Some(Action::AdjustVolume(5))),
            (named(NamedKey::ArrowDown), Some(Action::AdjustVolume(-5))),
            (character("m"), Some(Action::ToggleMute)),
            (character("M"), Some(Action::ToggleMute)),
            (character("["), Some(Action::AdjustSpeed(SpeedStep::Down))),
            (character("]"), Some(Action::AdjustSpeed(SpeedStep::Up))),
            (named(NamedKey::Backspace), Some(Action::ResetSpeed)),
            (character("O"), Some(Action::OpenFile)),
            (character("q"), Some(Action::Quit)),
            (character("x"), None),
        ] {
            assert_eq!(action_for(&key, false, false), action, "{key:?}");
            assert_eq!(action_for(&key, false, true), action, "{key:?}");
        }
    }

    #[test]
    fn fullscreen_keys_toggle_and_escape_leaves_before_quitting() {
        for key in [character("f"), character("F"), named(NamedKey::F11)] {
            assert_eq!(
                action_for(&key, false, false),
                Some(Action::EnterFullscreen)
            );
            assert_eq!(action_for(&key, false, true), Some(Action::LeaveFullscreen));
        }
        let escape = named(NamedKey::Escape);
        assert_eq!(
            action_for(&escape, false, true),
            Some(Action::LeaveFullscreen)
        );
        assert_eq!(action_for(&escape, false, false), Some(Action::Quit));
    }

    #[test]
    fn a_failed_load_leaves_fullscreen_only_without_media() {
        // Entering works while a file is loading, before it turns out to be bad.
        assert!(fullscreen_allowed(true, true));
        // The load failed and nothing is left to play, so fullscreen ends.
        assert!(!fullscreen_allowed(true, false));
        // A failure never puts a windowed player in fullscreen.
        assert!(!fullscreen_allowed(false, true));
        assert!(!fullscreen_allowed(false, false));
    }

    #[test]
    fn only_seeking_and_volume_repeat_while_a_key_is_held() {
        for fullscreen in [false, true] {
            for key in [
                character("f"),
                named(NamedKey::F11),
                named(NamedKey::Escape),
                named(NamedKey::Space),
                character("m"),
                character("M"),
                character("["),
                character("]"),
                named(NamedKey::Backspace),
                character("o"),
                character("q"),
            ] {
                assert_eq!(action_for(&key, true, fullscreen), None, "{key:?}");
            }
            for (key, action) in [
                (NamedKey::ArrowLeft, Action::Seek(-10)),
                (NamedKey::ArrowRight, Action::Seek(10)),
                (NamedKey::ArrowUp, Action::AdjustVolume(5)),
                (NamedKey::ArrowDown, Action::AdjustVolume(-5)),
            ] {
                assert_eq!(action_for(&named(key), true, fullscreen), Some(action));
            }
        }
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
