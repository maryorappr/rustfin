mod app;
mod chooser;
mod cli;
mod player;

use std::io::{self, Write};
use std::process::ExitCode;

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
    let command = cli::parse(std::env::args_os().skip(1))
        .map_err(|error| format!("{error}\n{}", cli::USAGE))?;
    write_banner(io::stdout().lock())?;
    match command {
        cli::Command::Version => Ok(()),
        cli::Command::Help => Ok(writeln!(io::stdout(), "{}", cli::USAGE)?),
        cli::Command::Play(file) => app::run(file),
    }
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
