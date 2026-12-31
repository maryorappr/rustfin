//! Rustfin's startup state, preferences and libmpv player.
//!
//! The window and its input handling live in the binary. The player only needs a
//! native window handle to render into.

pub mod config;
pub mod player;

use config::{Preferences, PreferencesError};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum View {
    Home,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WindowMode {
    Windowed,
}

/// The state a new launch begins with.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Startup {
    pub view: View,
    pub window: WindowMode,
    pub preferences: Preferences,
    /// Set when saved preferences were unusable and defaults replaced them.
    pub recovered_from: Option<PreferencesError>,
}

impl Startup {
    /// Always opens Home in a window, using defaults if preferences failed to load.
    pub fn new(loaded: Result<Preferences, PreferencesError>) -> Self {
        let (preferences, recovered_from) = match loaded {
            Ok(preferences) => (preferences, None),
            Err(error) => (Preferences::default(), Some(error)),
        };
        Self {
            view: View::Home,
            window: WindowMode::Windowed,
            preferences,
            recovered_from,
        }
    }
}
