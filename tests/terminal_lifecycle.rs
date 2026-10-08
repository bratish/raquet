//! Exercise the real executable and terminal attributes, not just UI buffers.
#![cfg(any(target_os = "linux", target_os = "macos"))]

use std::{
    fs::File,
    io::{self, Read, Write},
    mem::MaybeUninit,
    net::{TcpListener, TcpStream},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::process::CommandExt,
    },
    process::{Child, Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};

const DEADLINE: Duration = Duration::from_secs(10);

fn attributes(terminal: &File) -> libc::termios {
    // musl's tcgetattr writes the kernel's termios prefix, not every unused
    // slot in libc's larger c_cc array. Initialize the entire value first so
    // comparing those slots never reads uninitialized bytes.
    let mut value = MaybeUninit::zeroed();
    // SAFETY: valid initialized storage; tcgetattr fills supported fields.
    assert_eq!(
        unsafe { libc::tcgetattr(terminal.as_raw_fd(), value.as_mut_ptr()) },
        0
    );
    unsafe { value.assume_init() }
}

struct PtyProcess {
    child: Child,
    master: Option<File>,
    slave: File,
    before: libc::termios,
    output: Vec<u8>,
    _data: tempfile::TempDir,
}

impl PtyProcess {
    fn start() -> Self {
        Self::start_with_env(&[])
    }

    fn start_with_env(values: &[(&str, &std::ffi::OsStr)]) -> Self {
        let (mut master_fd, mut slave_fd) = (-1, -1);
        let mut size = libc::winsize {
            ws_row: 24,
            ws_col: 80,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        // SAFETY: valid output pointers; null name/settings request defaults.
        assert_eq!(
            unsafe {
                libc::openpty(
                    &mut master_fd,
                    &mut slave_fd,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::addr_of_mut!(size),
                )
            },
            0
        );
        // SAFETY: openpty returned two new descriptors, each owned exactly once.
        let master = unsafe { File::from_raw_fd(master_fd) };
        let slave = unsafe { File::from_raw_fd(slave_fd) };
        for fd in [master_fd, slave_fd] {
            // SAFETY: avoid leaking other tests' PTYs into concurrently spawned children.
            assert_ne!(
                unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) },
                -1
            );
        }
        let before = attributes(&slave);
        // SAFETY: fcntl only changes flags on this test's valid master descriptor.
        let flags = unsafe { libc::fcntl(master_fd, libc::F_GETFL) };
        assert_ne!(flags, -1);
        assert_ne!(
            unsafe { libc::fcntl(master_fd, libc::F_SETFL, flags | libc::O_NONBLOCK) },
            -1
        );
        let data = tempfile::tempdir().unwrap();
        // The override is test-only: run this statically built harness against
        // the extracted release executable in a compiler-free container.
        let binary = std::env::var_os("RAQUET_TEST_BINARY")
            .unwrap_or_else(|| env!("CARGO_BIN_EXE_raquet").into());
        let mut command = Command::new(binary);
        command
            .stdin(Stdio::from(slave.try_clone().unwrap()))
            .stdout(Stdio::from(slave.try_clone().unwrap()))
            .stderr(Stdio::from(slave.try_clone().unwrap()))
            .env("RAQUET_DATA_DIR", data.path())
            .env("TERM", "xterm-256color")
            .env("LANG", "C.UTF-8")
            .env("RAQUET_CLIPBOARD", "off")
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .env_remove("RUST_LOG");
        for name in [
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "ALL_PROXY",
            "NO_PROXY",
            "http_proxy",
            "https_proxy",
            "all_proxy",
            "no_proxy",
            "SSL_CERT_FILE",
            "SSL_CERT_DIR",
        ] {
            command.env_remove(name);
        }
        #[cfg(target_os = "linux")]
        if std::env::var_os("RAQUET_TEST_SYSTEM_TRUST").is_none() {
            // The client initializes system trust even for plain HTTP. Supply
            // a synthetic root so these tests also run in CA-free containers.
            // Package-install checks opt into the actual system store instead.
            let roots = data.path().join("test-ca.pem");
            let empty = data.path().join("empty-ca-dir");
            std::fs::write(&roots, linux_transport::tls_fixture().1).unwrap();
            std::fs::create_dir(&empty).unwrap();
            command
                .env("SSL_CERT_FILE", roots)
                .env("SSL_CERT_DIR", empty);
        }
        for (name, value) in values {
            command.env(name, value);
        }
        // Isolate the child without making it the terminal's controlling session.
        // macOS revokes a controlling slave when its session leader exits, which
        // would prevent checking the application's actual post-exit attributes.
        // SAFETY: the child calls only async-signal-safe syscalls before exec.
        unsafe {
            command.pre_exec(|| {
                if libc::setsid() == -1 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let child = command.spawn().unwrap();
        let mut process = Self {
            child,
            master: Some(master),
            slave,
            before,
            output: Vec::new(),
            _data: data,
        };
        let deadline = Instant::now() + DEADLINE;
        while !process.contains(b"\x1b[?25l") {
            process.drain();
            assert!(
                process.child.try_wait().unwrap().is_none(),
                "Exited before drawing UI"
            );
            assert!(Instant::now() < deadline, "Timed out starting terminal UI");
            thread::sleep(Duration::from_millis(5));
        }
        assert!(process.contains(b"\x1b[?1049h"));
        assert!(
            process.contains(b"\x1b[?2004h"),
            "bracketed paste not enabled"
        );
        assert_eq!(attributes(&process.slave).c_lflag & libc::ICANON, 0);
        process
    }

    fn contains(&self, bytes: &[u8]) -> bool {
        self.output.windows(bytes.len()).any(|part| part == bytes)
    }

    fn drain(&mut self) {
        let mut buffer = [0; 8192];
        loop {
            match self.master.as_mut().unwrap().read(&mut buffer) {
                Ok(0) => break,
                Ok(count) => self.output.extend_from_slice(&buffer[..count]),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                Err(error) if error.raw_os_error() == Some(libc::EIO) => break,
                Err(error) => panic!("Read test PTY: {error}"),
            }
        }
    }

    fn send(&mut self, bytes: &[u8]) {
        self.master.as_mut().unwrap().write_all(bytes).unwrap();
    }

    fn start_waiting_request(&mut self) -> TcpStream {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        self.send(
            format!(
                ":\x15get http://{}/waiting\r",
                listener.local_addr().unwrap()
            )
            .as_bytes(),
        );
        let deadline = Instant::now() + DEADLINE;
        loop {
            match listener.accept() {
                Ok((stream, _)) => return stream, // Deliberately do not send a response.
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                Err(error) => panic!("Accept loopback request: {error}"),
            }
            self.drain();
            assert!(Instant::now() < deadline, "HTTP request never connected");
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn signal(&mut self, signal: i32) {
        // SAFETY: positive PID belongs to this test's live child, never a group.
        assert!(self.child.try_wait().unwrap().is_none());
        assert_eq!(
            unsafe { libc::kill(self.child.id() as i32, signal) },
            0,
            "Send test signal: {}",
            io::Error::last_os_error()
        );
    }

    fn wait_and_check_restoration(&mut self) -> ExitStatus {
        let deadline = Instant::now() + DEADLINE;
        let status = loop {
            self.drain();
            if let Some(status) = self.child.try_wait().unwrap() {
                break status;
            }
            assert!(Instant::now() < deadline, "Application did not exit");
            thread::sleep(Duration::from_millis(5));
        };
        self.drain();
        let after = attributes(&self.slave);
        assert_eq!(
            after.c_iflag, self.before.c_iflag,
            "input flags not restored"
        );
        assert_eq!(
            after.c_oflag, self.before.c_oflag,
            "output flags not restored"
        );
        assert_eq!(
            after.c_cflag, self.before.c_cflag,
            "control flags not restored"
        );
        assert_eq!(
            after.c_lflag, self.before.c_lflag,
            "local flags not restored"
        );
        assert_eq!(
            after.c_cc, self.before.c_cc,
            "control characters not restored"
        );
        // SAFETY: both structures were initialized by tcgetattr.
        unsafe {
            assert_eq!(libc::cfgetispeed(&after), libc::cfgetispeed(&self.before));
            assert_eq!(libc::cfgetospeed(&after), libc::cfgetospeed(&self.before));
        }
        assert!(self.contains(b"\x1b[?1049l"), "alternate screen not left");
        assert!(self.contains(b"\x1b[?1006l"), "mouse capture not disabled");
        assert!(
            self.contains(b"\x1b[?2004l"),
            "bracketed paste not disabled"
        );
        assert!(self.contains(b"\x1b[?25h"), "cursor not restored");
        status
    }
}

impl Drop for PtyProcess {
    fn drop(&mut self) {
        // Clean up only the child/PTY owned by this test, including assertion failures.
        if self.child.try_wait().ok().flatten().is_none() {
            match self.child.kill() {
                Ok(()) => {
                    let _ = self.child.wait();
                }
                // A restrictive container policy can deny even SIGKILL.
                // Do not hang forever waiting for a child we couldn't stop;
                // the failed test and cleanup diagnostic must remain visible.
                Err(error) => eprintln!("Test child cleanup failed: {error}"),
            }
        }
        unsafe { libc::tcsetattr(self.slave.as_raw_fd(), libc::TCSANOW, &self.before) };
    }
}

fn check_signal(signal: i32, in_flight: bool) {
    let mut process = PtyProcess::start();
    let _connection = in_flight.then(|| process.start_waiting_request());
    process.signal(signal);
    assert_eq!(
        process.wait_and_check_restoration().code(),
        Some(128 + signal)
    );
}

#[test]
fn sigterm_restores_idle_terminal() {
    check_signal(libc::SIGTERM, false);
}
#[test]
fn sigint_restores_idle_terminal() {
    check_signal(libc::SIGINT, false);
}
#[test]
fn sighup_restores_idle_terminal() {
    check_signal(libc::SIGHUP, false);
}
#[test]
fn sigterm_restores_terminal_during_request() {
    check_signal(libc::SIGTERM, true);
}
#[test]
fn sigint_restores_terminal_during_request() {
    check_signal(libc::SIGINT, true);
}
#[test]
fn sighup_restores_terminal_during_request() {
    check_signal(libc::SIGHUP, true);
}

fn check_terminal_close(in_flight: bool) {
    let mut process = PtyProcess::start();
    let _connection = in_flight.then(|| process.start_waiting_request());
    // setsid without a controlling terminal means no implicit SIGHUP. Close
    // the emulator/SSH side, leaving only the application's terminal fds.
    drop(process.master.take().unwrap());
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        if let Some(status) = process.child.try_wait().unwrap() {
            assert_eq!(status.code(), Some(128 + libc::SIGHUP));
            return;
        }
        assert!(Instant::now() < deadline, "Raquet outlived its terminal");
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn closing_idle_terminal_exits_without_a_signal() {
    check_terminal_close(false);
}

#[test]
fn closing_terminal_during_request_exits_without_a_signal() {
    check_terminal_close(true);
}

#[test]
fn quit_restores_idle_terminal() {
    let mut process = PtyProcess::start();
    process.send(b":\x15quit\r");
    assert!(process.wait_and_check_restoration().success());
}

#[test]
fn quit_restores_terminal_during_request() {
    let mut process = PtyProcess::start();
    let _connection = process.start_waiting_request();
    process.send(b":\x15quit\r");
    assert!(process.wait_and_check_restoration().success());
}

fn wait_for_output(process: &mut PtyProcess, bytes: &[u8]) {
    let deadline = Instant::now() + DEADLINE;
    while !process.contains(bytes) {
        process.drain();
        assert!(
            process.child.try_wait().unwrap().is_none(),
            "Exited during paste"
        );
        assert!(
            Instant::now() < deadline,
            "Expected terminal output did not arrive"
        );
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn bracketed_paste_cannot_submit_a_quit_command() {
    let mut process = PtyProcess::start();
    process.send(b":\x15\x1b[200~quit\rnever-submit\x1b[201~");
    wait_for_output(&mut process, b"quitnever-submit");
    assert!(process.child.try_wait().unwrap().is_none());
    process.send(b"\x15quit\r");
    assert!(process.wait_and_check_restoration().success());
}

#[test]
fn ssh_mode_copies_pasted_url_through_osc52_without_a_display() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    // A synthetic SSH marker selects terminal mode even on a desktop host.
    let mut process = PtyProcess::start_with_env(&[
        ("RAQUET_CLIPBOARD", "auto".as_ref()),
        ("SSH_TTY", "/synthetic/ssh-tty".as_ref()),
    ]);
    let url = "https://example.invalid/clipboard-é";
    process.send(format!(":\x15\x1b[200~get {url}\x1b[201~").as_bytes());
    wait_for_output(&mut process, "clipboard-é".as_bytes());
    process.send(b"\x1b");
    thread::sleep(Duration::from_millis(100));
    process.send(b"c");
    let sequence = format!("\x1b]52;c;{}\x07", STANDARD.encode(url));
    wait_for_output(&mut process, sequence.as_bytes());
    assert!(
        !process.contains(b"\x1b]52;c;?"),
        "must never query the client clipboard"
    );
    process.send(b":\x15quit\r");
    assert!(process.wait_and_check_restoration().success());
}

#[cfg(target_os = "linux")]
#[path = "support/linux_transport.rs"]
mod linux_transport;
