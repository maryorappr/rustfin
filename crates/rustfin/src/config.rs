//! Device preferences stored as versioned JSON.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::{error, fmt, fs, io};

use serde::Deserialize;

const VERSION: u32 = 1;

/// Appearance settings for this device. Missing fields use their defaults and
/// unknown fields are ignored. Account data does not belong here.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq)]
#[serde(default)]
pub struct Preferences {
    pub theme: Theme,
    pub reduced_motion: bool,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

/// Why saved preferences could not be used. Carries no file contents or paths,
/// so it is safe to print and log.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PreferencesError {
    Unreadable,
    Malformed,
    UnsupportedVersion(u32),
}

impl fmt::Display for PreferencesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreadable => f.write_str("the preferences file could not be read"),
            Self::Malformed => f.write_str("the preferences file is malformed"),
            Self::UnsupportedVersion(version) => {
                write!(f, "preferences version {version} is not supported")
            }
        }
    }
}

impl error::Error for PreferencesError {}

/// Parses saved preferences.
pub fn load_preferences(bytes: &[u8]) -> Result<Preferences, PreferencesError> {
    #[derive(Deserialize)]
    struct Header {
        version: u32,
    }

    // Check the version first: other versions may give settings a new meaning.
    let Header { version } = parse(bytes)?;
    if version != VERSION {
        return Err(PreferencesError::UnsupportedVersion(version));
    }
    parse(bytes)
}

fn parse<'a, T: Deserialize<'a>>(bytes: &'a [u8]) -> Result<T, PreferencesError> {
    // Drop the serde error because its message can quote values from the file.
    serde_json::from_slice(bytes).map_err(|_| PreferencesError::Malformed)
}

/// Reads preferences from disk. A missing file is a fresh profile.
pub fn read_preferences(path: &Path) -> Result<Preferences, PreferencesError> {
    match fs::read(path) {
        Ok(bytes) => load_preferences(&bytes),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Preferences::default()),
        Err(_) => Err(PreferencesError::Unreadable),
    }
}

/// Finds the preferences file for this platform, looking up environment
/// variables through `var`. Returns `None` without a usable profile directory.
pub fn preferences_path(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let directory = |name| var(name).map(PathBuf::from).filter(|dir| dir.is_absolute());

    let base = if cfg!(windows) {
        directory("APPDATA")
    } else if cfg!(target_os = "macos") {
        directory("HOME").map(|home| home.join("Library/Application Support"))
    } else {
        directory("XDG_CONFIG_HOME").or_else(|| directory("HOME").map(|home| home.join(".config")))
    };
    base.map(|base| base.join("rustfin").join("preferences.json"))
}
