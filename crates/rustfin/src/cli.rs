//! Command-line parsing.

use std::ffi::OsString;
use std::path::PathBuf;

pub const USAGE: &str = "Usage: rustfin [--] [FILE]
       rustfin --version | --help

Keys: Space play/pause, Left/Right seek 10 s, Up/Down volume +/-5,
M mute, [ and ] speed -/+0.1x, Backspace reset speed, F or F11 fullscreen,
O open a file, Q quit, Esc leave fullscreen or quit.
A file can also be dropped on the window.";

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Play(Option<PathBuf>),
    Version,
    Help,
}

/// Parses the arguments that follow the program name.
pub fn parse(arguments: impl IntoIterator<Item = OsString>) -> Result<Command, String> {
    let mut file = None;
    let mut options_ended = false;
    for argument in arguments {
        if !options_ended {
            match argument.to_str() {
                Some("--") => {
                    options_ended = true;
                    continue;
                }
                Some("--version") => return Ok(Command::Version),
                Some("--help" | "-h") => return Ok(Command::Help),
                _ if argument.as_encoded_bytes().starts_with(b"-") => {
                    return Err(format!("unknown option {argument:?}"));
                }
                _ => {}
            }
        }
        if argument.is_empty() {
            return Err("the file path is empty".into());
        }
        if file.replace(PathBuf::from(argument)).is_some() {
            return Err("only one file can be opened; quote paths that contain spaces".into());
        }
    }
    Ok(Command::Play(file))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_all(arguments: &[&str]) -> Result<Command, String> {
        parse(arguments.iter().map(OsString::from))
    }

    fn play(path: &str) -> Result<Command, String> {
        Ok(Command::Play(Some(path.into())))
    }

    #[test]
    fn accepts_no_file_or_one_path_with_spaces() {
        assert_eq!(parse_all(&[]), Ok(Command::Play(None)));
        assert_eq!(parse_all(&["my home video.mkv"]), play("my home video.mkv"));
    }

    #[test]
    fn double_dash_allows_a_leading_dash() {
        assert_eq!(parse_all(&["--", "-clip.mp4"]), play("-clip.mp4"));
        assert_eq!(parse_all(&["--", "--version"]), play("--version"));
    }

    #[test]
    fn recognizes_informational_options() {
        assert_eq!(parse_all(&["--version"]), Ok(Command::Version));
        assert_eq!(parse_all(&["-h"]), Ok(Command::Help));
    }

    #[test]
    fn rejects_unknown_options_extra_files_and_empty_paths() {
        assert!(parse_all(&["--fullscreen"]).is_err());
        assert!(parse_all(&["unquoted", "path.mp4"]).is_err());
        assert!(parse_all(&[""]).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn keeps_non_unicode_paths_intact() {
        use std::os::unix::ffi::OsStringExt;
        let name = OsString::from_vec(vec![b'a', 0xff]);
        assert_eq!(parse([name.clone()]), Ok(Command::Play(Some(name.into()))));
    }
}
