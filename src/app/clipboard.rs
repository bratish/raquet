//! Session-owned native clipboard and write-only terminal clipboard requests.
use base64::{engine::general_purpose::STANDARD, Engine};
use std::io::{self, Write};

/// Bound terminal output; terminals may impose a smaller limit of their own.
pub const MAX_TERMINAL_COPY_BYTES: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipboardMode {
    Auto,
    Native,
    Terminal,
    Off,
}

impl ClipboardMode {
    fn parse(value: &str, remote: bool) -> Result<Self, String> {
        match value {
            "auto" if remote => Ok(Self::Terminal),
            "auto" => Ok(Self::Auto),
            "native" => Ok(Self::Native),
            "terminal" => Ok(Self::Terminal),
            "off" => Ok(Self::Off),
            _ => Err("RAQUET_CLIPBOARD must be auto, native, terminal or off".into()),
        }
    }
}

trait NativeClipboard: Send {
    fn set_text(&mut self, text: &str) -> Result<(), String>;
    fn get_text(&mut self) -> Result<String, String>;
}

impl NativeClipboard for arboard::Clipboard {
    fn set_text(&mut self, text: &str) -> Result<(), String> {
        arboard::Clipboard::set_text(self, text).map_err(|_| "Native clipboard copy failed".into())
    }

    fn get_text(&mut self) -> Result<String, String> {
        arboard::Clipboard::get_text(self).map_err(|_| "No clipboard text is available".into())
    }
}

pub struct ClipboardService {
    mode: ClipboardMode,
    // In particular, X11 needs the owner to remain alive to serve paste requests.
    native: Option<Box<dyn NativeClipboard>>,
    pending: Option<String>,
}

impl ClipboardService {
    pub fn new(mode: ClipboardMode) -> Self {
        Self {
            mode,
            native: None,
            pending: None,
        }
    }

    pub fn from_environment() -> Result<Self, String> {
        let value = match std::env::var("RAQUET_CLIPBOARD") {
            Ok(value) => value,
            Err(std::env::VarError::NotPresent) => "auto".into(),
            Err(_) => return Err("RAQUET_CLIPBOARD must contain valid text".into()),
        };
        let remote = ["SSH_CONNECTION", "SSH_CLIENT", "SSH_TTY"]
            .iter()
            .any(|name| std::env::var_os(name).is_some());
        Ok(Self::new(ClipboardMode::parse(&value, remote)?))
    }

    fn native(&mut self) -> Result<&mut Box<dyn NativeClipboard>, String> {
        if self.native.is_none() {
            self.native = Some(Box::new(arboard::Clipboard::new().map_err(|_| {
                "Native clipboard is unavailable; use your terminal's paste shortcut".to_string()
            })?));
        }
        Ok(self.native.as_mut().expect("initialized native clipboard"))
    }

    pub fn copy(&mut self, text: &str) -> Result<&'static str, String> {
        self.pending = None;
        if self.mode == ClipboardMode::Off {
            return Err("Clipboard access is disabled by RAQUET_CLIPBOARD=off".into());
        }
        if text.is_empty() {
            return Err("Nothing to copy".into());
        }
        if matches!(self.mode, ClipboardMode::Auto | ClipboardMode::Native) {
            match self.native().and_then(|native| native.set_text(text)) {
                Ok(()) => return Ok("Copied to clipboard"),
                Err(error) if self.mode == ClipboardMode::Native => return Err(error),
                Err(_) => {}
            }
        }
        if text.len() > MAX_TERMINAL_COPY_BYTES {
            return Err("Terminal copy exceeds 64 KiB; select a smaller region or use native clipboard mode".into());
        }
        // Encode all data, including control characters. Never issue clipboard queries.
        self.pending = Some(format!(
            "\x1b]52;c;{}\x07",
            STANDARD.encode(text.as_bytes())
        ));
        Ok("Copy requested via terminal; terminal clipboard permission is required")
    }

    pub fn paste(&mut self) -> Result<String, String> {
        match self.mode {
            ClipboardMode::Off => Err("Clipboard access is disabled; use your terminal's paste shortcut".into()),
            ClipboardMode::Terminal => Err("Use your local terminal's paste shortcut; remote clipboard reading is not supported".into()),
            _ => self.native()?.get_text(),
        }
    }

    /// Called only by the terminal event loop, after an explicit copy action.
    pub fn flush(&mut self, output: &mut impl Write) -> io::Result<()> {
        if let Some(sequence) = self.pending.take() {
            output.write_all(sequence.as_bytes())?;
            output.flush()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn ssh_auto_uses_terminal_but_explicit_modes_are_respected() {
        assert_eq!(
            ClipboardMode::parse("auto", true).unwrap(),
            ClipboardMode::Terminal
        );
        assert_eq!(
            ClipboardMode::parse("auto", false).unwrap(),
            ClipboardMode::Auto
        );
        assert_eq!(
            ClipboardMode::parse("native", true).unwrap(),
            ClipboardMode::Native
        );
        assert_eq!(
            ClipboardMode::parse("off", true).unwrap(),
            ClipboardMode::Off
        );
        assert!(ClipboardMode::parse("bad", false).is_err());
    }

    #[test]
    fn terminal_copy_is_encoded_bounded_write_only_and_one_shot() {
        let mut service = ClipboardService::new(ClipboardMode::Terminal);
        let text = "é\n\x1b]52;c;evil\x07";
        service.copy(text).unwrap();
        let mut output = Vec::new();
        service.flush(&mut output).unwrap();
        assert_eq!(
            output,
            format!("\x1b]52;c;{}\x07", STANDARD.encode(text)).as_bytes()
        );
        let count = output.len();
        service.flush(&mut output).unwrap();
        assert_eq!(output.len(), count);
        assert!(service.paste().unwrap_err().contains("local terminal"));
        service.copy(&"x".repeat(MAX_TERMINAL_COPY_BYTES)).unwrap();
        assert!(service
            .copy(&"x".repeat(MAX_TERMINAL_COPY_BYTES + 1))
            .is_err());
        assert!(service.pending.is_none());
    }

    #[test]
    fn disabled_service_never_reads_or_emits_clipboard_data() {
        let mut service = ClipboardService::new(ClipboardMode::Off);
        assert!(service.copy("secret").is_err());
        assert!(service.paste().is_err());
        let mut output = Vec::new();
        service.flush(&mut output).unwrap();
        assert!(output.is_empty());
        assert!(service.native.is_none());
    }

    struct FakeClipboard(Arc<Mutex<(String, usize)>>);
    impl NativeClipboard for FakeClipboard {
        fn set_text(&mut self, text: &str) -> Result<(), String> {
            self.0.lock().unwrap().0 = text.into();
            Ok(())
        }
        fn get_text(&mut self) -> Result<String, String> {
            Ok(self.0.lock().unwrap().0.clone())
        }
    }
    impl Drop for FakeClipboard {
        fn drop(&mut self) {
            self.0.lock().unwrap().1 += 1;
        }
    }

    #[test]
    fn native_handle_survives_multiple_copy_and_paste_actions() {
        let state = Arc::new(Mutex::new((String::new(), 0)));
        let mut service = ClipboardService::new(ClipboardMode::Auto);
        service.native = Some(Box::new(FakeClipboard(state.clone())));
        service.copy("first").unwrap();
        assert_eq!(service.paste().unwrap(), "first");
        service.copy("second").unwrap();
        assert_eq!(service.paste().unwrap(), "second");
        assert_eq!(state.lock().unwrap().1, 0);
        assert!(service.pending.is_none());
        drop(service);
        assert_eq!(state.lock().unwrap().1, 1);
    }

    #[test]
    fn failed_terminal_write_is_reported_and_not_retried() {
        struct Broken;
        impl Write for Broken {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::ErrorKind::BrokenPipe.into())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let mut service = ClipboardService::new(ClipboardMode::Terminal);
        service.copy("text").unwrap();
        assert!(service.flush(&mut Broken).is_err());
        assert!(service.pending.is_none());
    }
}
