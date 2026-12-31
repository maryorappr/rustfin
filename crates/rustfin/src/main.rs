use std::env;
use std::io::{self, Write};

use rustfin::Startup;
use rustfin::config::{Preferences, preferences_path, read_preferences};

fn main() -> io::Result<()> {
    let loaded = match preferences_path(|name| env::var_os(name)) {
        Some(path) => read_preferences(&path),
        None => Ok(Preferences::default()),
    };
    let startup = Startup::new(loaded);
    if let Some(error) = startup.recovered_from {
        // Startup must continue even when stderr is closed.
        let _ = writeln!(io::stderr(), "Using default preferences: {error}.");
    }
    write_banner(io::stdout().lock())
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
