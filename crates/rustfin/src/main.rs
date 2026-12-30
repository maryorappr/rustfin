use std::error::Error;
use std::io::{self, Write};
use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoop},
    window::{Window, WindowId},
};

fn main() -> Result<(), Box<dyn Error>> {
    write_banner(io::stdout().lock())?;
    if std::env::args_os().nth(1).as_deref() == Some("--version".as_ref()) {
        return Ok(());
    }

    let mut app = Rustfin::default();
    EventLoop::new()?.run_app(&mut app)?;
    if let Some(error) = app.startup_error {
        return Err(error.into());
    }
    Ok(())
}

#[derive(Default)]
struct Rustfin {
    window: Option<Window>,
    startup_error: Option<winit::error::OsError>,
}

impl ApplicationHandler for Rustfin {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attributes = Window::default_attributes().with_title("Rustfin");
        match event_loop.create_window(attributes) {
            Ok(window) => self.window = Some(window),
            Err(error) => {
                self.startup_error = Some(error);
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if matches!(event, WindowEvent::CloseRequested) {
            event_loop.exit();
        }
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
