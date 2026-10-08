//! Linux trust-store and hostname checks through the real terminal executable.
use super::*;
use rcgen::{BasicConstraints, CertificateParams, IsCa, Issuer, KeyPair, KeyUsagePurpose};
use std::{fs, net::UdpSocket, sync::Arc};
use tokio_rustls::rustls;

fn request_status(process: &mut PtyProcess, url: &str) -> Option<u64> {
    process.send(format!(":\x15get {url}\r").as_bytes());
    let deadline = Instant::now() + DEADLINE;
    loop {
        process.drain();
        if let Ok(bytes) = fs::read(process._data.path().join("history.json")) {
            let history: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            if let Some(entry) = history.as_array().unwrap().last() {
                return entry["response"]["status"].as_u64();
            }
        }
        assert!(process.child.try_wait().unwrap().is_none());
        assert!(Instant::now() < deadline, "No completed request in history");
        thread::sleep(Duration::from_millis(5));
    }
}

fn server(tls: Option<Arc<rustls::ServerConfig>>) -> (u16, thread::JoinHandle<bool>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let task = thread::spawn(move || {
        let deadline = Instant::now() + DEADLINE;
        let stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                Err(error) => panic!("Accept: {error}"),
            }
            if Instant::now() >= deadline {
                return false;
            }
            thread::sleep(Duration::from_millis(5));
        };
        stream.set_read_timeout(Some(DEADLINE)).unwrap();
        stream.set_write_timeout(Some(DEADLINE)).unwrap();
        fn respond(mut stream: impl Read + Write) -> bool {
            let mut request = [0; 4096];
            match stream.read(&mut request) {
                Ok(count) if count > 0 => stream
                    .write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
                    )
                    .is_ok(),
                _ => false, // A rejected TLS handshake is an expected negative case.
            }
        }
        match tls {
            Some(config) => respond(rustls::StreamOwned::new(
                rustls::ServerConnection::new(config).unwrap(),
                stream,
            )),
            None => respond(stream),
        }
    });
    (port, task)
}

pub(super) fn tls_fixture() -> (Arc<rustls::ServerConfig>, String) {
    dated_fixture(false)
}

fn dated_fixture(expired: bool) -> (Arc<rustls::ServerConfig>, String) {
    let mut params = CertificateParams::new(Vec::<String>::new()).unwrap();
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    params.key_usages.push(KeyUsagePurpose::KeyCertSign);
    let key = KeyPair::generate().unwrap();
    let ca = params.self_signed(&key).unwrap();
    let issuer = Issuer::new(params, key);
    let key = KeyPair::generate().unwrap();
    let mut leaf_params = CertificateParams::new(vec!["localhost".into()]).unwrap();
    if expired {
        leaf_params.not_before = rcgen::date_time_ymd(2019, 1, 1);
        leaf_params.not_after = rcgen::date_time_ymd(2020, 1, 1);
    }
    let leaf = leaf_params.signed_by(&key, &issuer).unwrap();
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::aws_lc_rs::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(
        vec![leaf.der().clone()],
        rustls::pki_types::PrivatePkcs8KeyDer::from(key.serialize_der()).into(),
    )
    .unwrap();
    (Arc::new(config), ca.pem())
}

fn check_tls(trusted: bool, hostname: &str, expired: bool) {
    let (config, ca) = dated_fixture(expired);
    let certificates = tempfile::tempdir().unwrap();
    let roots = certificates.path().join("ca.pem");
    let empty_dir = certificates.path().join("empty");
    fs::create_dir(&empty_dir).unwrap();
    // A valid but unrelated root proves rejection isn't merely a missing file.
    fs::write(&roots, if trusted { ca } else { tls_fixture().1 }).unwrap();
    let mut process = PtyProcess::start_with_env(&[
        ("SSL_CERT_FILE", roots.as_os_str()),
        ("SSL_CERT_DIR", empty_dir.as_os_str()),
    ]);
    let (port, task) = server(Some(config));
    let expected = trusted && hostname == "localhost" && !expired;
    assert_eq!(
        request_status(&mut process, &format!("https://{hostname}:{port}/")),
        expected.then_some(200)
    );
    assert_eq!(task.join().unwrap(), expected);
    process.send(b":\x15quit\r");
    assert!(process.wait_and_check_restoration().success());
}

#[test]
fn https_accepts_explicit_private_ca() {
    check_tls(true, "localhost", false);
}

#[test]
fn https_rejects_untrusted_ca() {
    check_tls(false, "localhost", false);
}

#[test]
fn https_rejects_wrong_hostname_with_trusted_ca() {
    check_tls(true, "127.0.0.1", false);
}

#[test]
fn https_rejects_expired_leaf_with_trusted_ca() {
    check_tls(true, "localhost", true);
}

#[test]
fn missing_ca_bundle_fails_closed_for_http_and_https() {
    let certificates = tempfile::tempdir().unwrap();
    let roots = certificates.path().join("empty.pem");
    fs::write(&roots, "").unwrap();
    let empty_dir = certificates.path().join("empty");
    fs::create_dir(&empty_dir).unwrap();
    for tls in [false, true] {
        let mut process = PtyProcess::start_with_env(&[
            ("SSL_CERT_FILE", roots.as_os_str()),
            ("SSL_CERT_DIR", empty_dir.as_os_str()),
        ]);
        // Current Reqwest platform verification initializes before either
        // protocol is sent. No roots means even plain HTTP cannot connect.
        // Keep this limitation explicit; never bypass certificate checks.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let scheme = if tls { "https" } else { "http" };
        assert_eq!(
            request_status(&mut process, &format!("{scheme}://localhost:{port}/")),
            None
        );
        assert_eq!(
            listener.accept().unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        process.send(b":\x15quit\r");
        assert!(process.wait_and_check_restoration().success());
    }
}

#[test]
fn hostname_http_request() {
    // Ordinary runs exercise localhost resolution. Isolated container runs set
    // RAQUET_TEST_DNS=1 and nameserver 127.0.0.1, proving real UDP DNS resolution
    // with no external network or changes to the host's resolver configuration.
    let use_dns = std::env::var_os("RAQUET_TEST_DNS").is_some();
    let dns = use_dns.then(|| {
        let socket = UdpSocket::bind("127.0.0.1:53").unwrap();
        socket.set_read_timeout(Some(DEADLINE)).unwrap();
        thread::spawn(move || {
            let mut query = [0; 512];
            let mut answered = false;
            // musl asks A and AAAA; return a loopback A record and empty AAAA.
            for _ in 0..2 {
                let (size, peer) = socket.recv_from(&mut query).unwrap();
                assert!(size >= 29);
                assert_eq!(&query[12..25], b"\x06raquet\x04test\0");
                let ipv4 = query[25..27] == [0, 1];
                let mut reply = query[..size].to_vec();
                reply[2..4].copy_from_slice(&[0x81, 0x80]);
                reply[6..12].fill(0);
                if ipv4 {
                    reply[7] = 1;
                    reply.extend_from_slice(&[
                        0xc0, 0x0c, 0, 1, 0, 1, 0, 0, 0, 0, 0, 4, 127, 0, 0, 1,
                    ]);
                    answered = true;
                }
                socket.send_to(&reply, peer).unwrap();
            }
            answered
        })
    });
    let hostname = if use_dns { "raquet.test" } else { "localhost" };
    let mut process = PtyProcess::start();
    let (port, task) = server(None);
    assert_eq!(
        request_status(&mut process, &format!("http://{hostname}:{port}/")),
        Some(200)
    );
    assert!(task.join().unwrap());
    if let Some(dns) = dns {
        assert!(dns.join().unwrap());
    }
    process.send(b":\x15quit\r");
    assert!(process.wait_and_check_restoration().success());
}
