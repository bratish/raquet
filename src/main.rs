use anyhow::{bail, Context, Result};
use crossterm::{
    event::{
        self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
        Event, KeyEventKind,
    },
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use raquet::{app::App, ui};
use ratatui::prelude::*;
use std::io::{self, IsTerminal};
use std::process::ExitCode;
#[cfg(unix)]
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    mpsc, Arc,
};
use std::time::Duration;

const FRAME_INTERVAL: Duration = Duration::from_millis(16);

struct TerminalInput {
    #[cfg(unix)]
    receiver: mpsc::Receiver<io::Result<Event>>,
}

impl TerminalInput {
    fn new() -> io::Result<Self> {
        #[cfg(unix)]
        {
            // Crossterm's Unix reader can stay inside read() after a PTY
            // disappears. Keep it off the thread responsible for shutdown.
            // A bounded channel preserves input order and applies backpressure.
            let (sender, receiver) = mpsc::sync_channel(1);
            std::thread::Builder::new()
                .name("terminal-input".into())
                .spawn(move || loop {
                    let event = event::read();
                    let failed = event.is_err();
                    if sender.send(event).is_err() || failed {
                        break;
                    }
                })?;
            // This executable owns the reader for its lifetime. Do not join
            // it on shutdown: a disconnected PTY may never release read().
            Ok(Self { receiver })
        }
        #[cfg(not(unix))]
        Ok(Self {})
    }

    fn next(&self) -> io::Result<Option<Event>> {
        #[cfg(unix)]
        match self.receiver.recv_timeout(FRAME_INTERVAL) {
            Ok(event) => event.map(Some),
            Err(mpsc::RecvTimeoutError::Timeout) => Ok(None),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                Err(io::Error::other("Terminal input reader stopped"))
            }
        }
        #[cfg(not(unix))]
        {
            if event::poll(FRAME_INTERVAL)? {
                return event::read().map(Some);
            }
            Ok(None)
        }
    }
}

struct ShutdownSignals {
    #[cfg(unix)]
    received: Arc<AtomicUsize>,
    #[cfg(unix)]
    registrations: Vec<signal_hook::SigId>,
}

impl ShutdownSignals {
    fn new() -> io::Result<Self> {
        #[cfg(unix)]
        {
            use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
            let mut shutdown = Self {
                received: Arc::new(AtomicUsize::new(0)),
                registrations: Vec::new(),
            };
            for signal in [SIGINT, SIGTERM, SIGHUP] {
                // Signal handlers only set a flag. Terminal I/O must happen in
                // normal execution, where the terminal guard can restore it.
                shutdown
                    .registrations
                    .push(signal_hook::flag::register_usize(
                        signal,
                        Arc::clone(&shutdown.received),
                        signal as usize,
                    )?);
            }
            Ok(shutdown)
        }
        #[cfg(not(unix))]
        Ok(Self {})
    }

    fn exit_code(&self) -> io::Result<Option<ExitCode>> {
        #[cfg(unix)]
        {
            let signal = self.received.load(Ordering::Relaxed);
            if signal != 0 {
                return Ok(Some(ExitCode::from((128 + signal) as u8)));
            }
            // Request read readiness as well: on macOS polling a PTY with
            // events=0 can miss hangup. Never consume input on this thread.
            let mut fd = libc::pollfd {
                fd: libc::STDIN_FILENO,
                events: libc::POLLIN,
                revents: 0,
            };
            // SAFETY: fd is a valid one-entry array; zero timeout cannot block.
            if unsafe { libc::poll(&mut fd, 1, 0) } == -1 {
                let err = io::Error::last_os_error();
                if err.kind() == io::ErrorKind::Interrupted {
                    return Ok(None); // recheck the signal flag on the next tick
                }
                return Err(err);
            }
            let disconnected = fd.revents & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL) != 0;
            Ok(disconnected.then(|| ExitCode::from((128 + libc::SIGHUP) as u8)))
        }
        #[cfg(not(unix))]
        Ok(None)
    }
}

impl Drop for ShutdownSignals {
    fn drop(&mut self) {
        #[cfg(unix)]
        for registration in self.registrations.drain(..) {
            signal_hook::low_level::unregister(registration);
        }
    }
}

struct TerminalGuard;

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        restore_terminal();
    }
}

fn restore_terminal() {
    let _ = disable_raw_mode();
    let _ = execute!(
        io::stdout(),
        LeaveAlternateScreen,
        DisableBracketedPaste,
        DisableMouseCapture,
        crossterm::cursor::Show
    );
}

#[tokio::main]
async fn main() -> Result<ExitCode> {
    match std::env::args().nth(1).as_deref() {
        Some("--version" | "-V") => {
            println!("raquet {}", env!("CARGO_PKG_VERSION"));
            return Ok(ExitCode::SUCCESS);
        }
        Some("--help" | "-h") => {
            println!("Raquet: terminal HTTP client\n\nUsage: raquet [--help | --version]\n\nLaunch without arguments to open the terminal interface.\nPress : for commands, Tab to move between panels, and :quit to exit.\nData: ~/.raquet (override with RAQUET_DATA_DIR).");
            return Ok(ExitCode::SUCCESS);
        }
        Some(arg) => bail!("Unknown argument: {arg}. Run raquet --help."),
        None => {}
    }
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        bail!("Raquet needs an interactive terminal. Run raquet --help for usage.");
    }

    // Logging is opt-in; normal startup does not create files in the working directory.
    if std::env::var_os("RUST_LOG").is_some() {
        let directory = raquet::data::storage::data_dir()?;
        std::fs::create_dir_all(&directory)?;
        let mut options = std::fs::OpenOptions::new();
        options.create(true).append(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let log = options
            .open(directory.join("raquet.log"))
            .context("Open log file")?;
        env_logger::Builder::from_default_env()
            .target(env_logger::Target::Pipe(Box::new(log)))
            .write_style(env_logger::WriteStyle::Never)
            .init();
    }

    let mut app = App::new()?;
    app.clipboard =
        raquet::app::clipboard::ClipboardService::from_environment().map_err(anyhow::Error::msg)?;
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore_terminal();
        hook(info);
    }));

    let shutdown = ShutdownSignals::new().context("Register shutdown signals")?;
    enable_raw_mode()?;
    let _guard = TerminalGuard;
    let mut stdout = io::stdout();
    execute!(
        stdout,
        EnterAlternateScreen,
        EnableMouseCapture,
        EnableBracketedPaste
    )?;
    let mut discard = io::sink();
    let mut terminal = Terminal::new(CrosstermBackend::new(&mut stdout as &mut dyn io::Write))?;
    let result = run_app(&mut terminal, app, &shutdown).await;
    // TerminalGuard owns best-effort restoration (including showing the
    // cursor). Ratatui's duplicate Drop writes an error to stderr if showing
    // the cursor fails; stderr can be the very same disconnected terminal.
    *terminal.backend_mut() = CrosstermBackend::new(&mut discard);
    // A draw or input error may be the first observation of the same hangup.
    match shutdown.exit_code()? {
        Some(code) => Ok(code),
        None => result,
    }
}

async fn run_app(
    terminal: &mut Terminal<CrosstermBackend<impl io::Write>>,
    mut app: App,
    shutdown: &ShutdownSignals,
) -> Result<ExitCode> {
    let input = TerminalInput::new()?;
    let mut redraw = true;
    loop {
        // The loop polls input at most every 16 ms when idle. Returning normally
        // restores the terminal before the process reports its signal exit code.
        if let Some(code) = shutdown.exit_code()? {
            return Ok(code);
        }
        let was_loading = app.is_loading;
        app.check_pending_responses();
        if redraw || was_loading || app.is_loading {
            terminal.draw(|f| ui::draw(f, &mut app))?;
        }
        redraw = false;
        if let Some(event) = input.next()? {
            redraw = true;
            match event {
                Event::Key(key) if key.kind == KeyEventKind::Press => {
                    if app.handle_key(key).await {
                        break;
                    }
                }
                Event::Mouse(mouse) if app.handle_mouse(mouse) => {
                    break;
                }
                Event::Paste(text) => raquet::app::InputHandler::handle_paste(&mut app, &text),
                _ => {}
            }
            if app.clipboard.flush(terminal.backend_mut()).is_err() {
                app.command_message = Some("Could not write the terminal clipboard request".into());
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}
