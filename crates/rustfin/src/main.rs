mod app;
mod chooser;
mod cli;
mod player;

use std::env;
use std::io::{self, Write};
use std::process::ExitCode;

use rustfin::Startup;
use rustfin::config::{Preferences, preferences_path, read_preferences};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("rustfin: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let command =
        cli::parse(env::args_os().skip(1)).map_err(|error| format!("{error}\n{}", cli::USAGE))?;
    // Every valid command loads preferences, so `--version` can check them
    // without a display or libmpv.
    let startup = load_startup();
    write_banner(io::stdout().lock())?;
    match command {
        cli::Command::Version => Ok(()),
        cli::Command::Help => Ok(writeln!(io::stdout(), "{}", cli::USAGE)?),
        cli::Command::Play(file) => app::run(file, startup.preferences.theme),
    }
}

/// Loads the saved preferences. Unusable ones cause a warning, never a failure.
fn load_startup() -> Startup {
    let loaded = match preferences_path(|name| env::var_os(name)) {
        Some(path) => read_preferences(&path),
        None => Ok(Preferences::default()),
    };
    let startup = Startup::new(loaded);
    if let Some(error) = startup.recovered_from {
        // Startup must continue even when stderr is closed.
        let _ = writeln!(io::stderr(), "Using default preferences: {error}.");
    }
    startup
}

fn write_banner(mut output: impl Write) -> io::Result<()> {
    writeln!(output, "Rustfin {}", env!("CARGO_PKG_VERSION"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn banner_prints_name_and_package_version_on_one_line() {
        let mut output = Vec::new();
        write_banner(&mut output).unwrap();

        let expected = concat!("Rustfin ", env!("CARGO_PKG_VERSION"), "\n");
        assert_eq!(output, expected.as_bytes());
    }

    #[test]
    fn banner_propagates_write_errors() {
        let mut buffer = [0_u8; 1];
        let error = write_banner(&mut buffer[..]).unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::WriteZero);
    }
}
