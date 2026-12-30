use std::io::{self, Write};

fn main() -> io::Result<()> {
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
