use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use rustfin::config::{
    Preferences, PreferencesError, Theme, load_preferences, preferences_path, read_preferences,
};
use rustfin::{Startup, View, WindowMode};

/// A scratch profile directory, removed when the test ends.
struct Profile(PathBuf);

impl Profile {
    fn new(name: &str) -> Self {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        Self(root)
    }

    fn preferences_path(&self) -> PathBuf {
        preferences_path(|_| Some(self.0.clone().into())).unwrap()
    }

    fn write_preferences(&self, bytes: &[u8]) {
        let path = self.preferences_path();
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    /// Runs the real startup path. `--version` loads preferences like any other
    /// launch but exits before opening a window, which would block the test.
    fn launch(&self) -> Output {
        Command::new(env!("CARGO_BIN_EXE_rustfin"))
            .arg("--version")
            .env("APPDATA", &self.0)
            .env("HOME", &self.0)
            .env("XDG_CONFIG_HOME", &self.0)
            .output()
            .unwrap()
    }
}

impl Drop for Profile {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn banner() -> String {
    format!("Rustfin {}\n", env!("CARGO_PKG_VERSION"))
}

#[test]
fn fresh_profile_opens_home_windowed() {
    let profile = Profile::new("fresh");
    let startup = Startup::new(read_preferences(&profile.preferences_path()));

    assert_eq!(startup.view, View::Home);
    assert_eq!(startup.window, WindowMode::Windowed);
    assert_eq!(startup.preferences, Preferences::default());
    assert_eq!(startup.recovered_from, None);

    let output = profile.launch();
    assert!(output.status.success());
    assert_eq!(String::from_utf8(output.stdout).unwrap(), banner());
    assert!(output.stderr.is_empty());
}

#[test]
fn no_optional_service_is_configured() {
    // Listing every field makes this fail to compile when one is added, so a
    // service setting cannot appear without this default being reviewed.
    let Preferences {
        theme,
        reduced_motion,
    } = Preferences::default();

    assert_eq!(theme, Theme::System);
    assert!(!reduced_motion);
}

#[test]
fn saved_preferences_are_applied() {
    let profile = Profile::new("saved");
    profile.write_preferences(br#"{"version":1,"theme":"dark","reduced_motion":true}"#);
    let startup = Startup::new(read_preferences(&profile.preferences_path()));

    assert_eq!(startup.preferences.theme, Theme::Dark);
    assert!(startup.preferences.reduced_motion);
    assert_eq!(startup.recovered_from, None);
    assert!(profile.launch().stderr.is_empty());
}

#[test]
fn missing_and_unknown_settings_are_tolerated() {
    let preferences =
        load_preferences(br#"{"version":1,"theme":"light","added_later":[1,2]}"#).unwrap();

    assert_eq!(preferences.theme, Theme::Light);
    assert!(!preferences.reduced_motion);
}

#[test]
fn corrupt_preferences_recovers() {
    let cases: [&[u8]; 7] = [
        b"",
        b"{",
        b"\xff\xfe\x00",
        b"null",
        br#"{"theme":"dark"}"#,
        br#"{"version":"1"}"#,
        br#"{"version":1,"theme":"dark","reduced_motion":"yes"}"#,
    ];
    for bytes in cases {
        let result = load_preferences(bytes);
        assert_eq!(result, Err(PreferencesError::Malformed), "{bytes:?}");

        let startup = Startup::new(result);
        assert_eq!(startup.view, View::Home);
        assert_eq!(startup.window, WindowMode::Windowed);
        assert_eq!(startup.preferences, Preferences::default());
        assert_eq!(startup.recovered_from, Some(PreferencesError::Malformed));
    }
}

#[test]
fn unsupported_versions_recover() {
    // The theme uses a value this build does not know. The version must be
    // reported, not the unfamiliar setting.
    for version in [0, 2] {
        let json = format!(r#"{{"version":{version},"theme":"sepia"}}"#);
        assert_eq!(
            load_preferences(json.as_bytes()),
            Err(PreferencesError::UnsupportedVersion(version))
        );
    }
}

#[test]
fn unreadable_preferences_recover() {
    let profile = Profile::new("unreadable");
    // A directory where the file should be fails to read on every platform.
    fs::create_dir_all(profile.preferences_path()).unwrap();

    assert_eq!(
        read_preferences(&profile.preferences_path()),
        Err(PreferencesError::Unreadable)
    );
}

#[test]
fn recovery_hides_contents_and_keeps_the_file() {
    let profile = Profile::new("private");
    let contents = br#"{"version":1,"theme":"synthetic-secret-token"}"#;
    profile.write_preferences(contents);

    let output = profile.launch();
    let stderr = String::from_utf8(output.stderr).unwrap();

    assert!(output.status.success());
    assert_eq!(String::from_utf8(output.stdout).unwrap(), banner());
    assert!(stderr.contains("default"), "{stderr}");
    assert!(!stderr.contains("synthetic-secret-token"), "{stderr}");
    assert!(!stderr.contains(profile.0.to_str().unwrap()), "{stderr}");
    assert_eq!(fs::read(profile.preferences_path()).unwrap(), contents);
}

#[test]
fn unusable_profile_locations_are_ignored() {
    assert_eq!(preferences_path(|_| None), None);
    assert_eq!(preferences_path(|_| Some("".into())), None);
    assert_eq!(preferences_path(|_| Some("relative".into())), None);
}
