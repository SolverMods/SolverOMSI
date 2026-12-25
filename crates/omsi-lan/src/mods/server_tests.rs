use super::*;

fn hosting() -> (Option<Server>, SocketAddr) {
    hosting_with_accept(TcpListener::accept)
}

fn hosting_with_accept(
    accept: impl FnMut(&TcpListener) -> std::io::Result<(TcpStream, SocketAddr)> + Send + 'static,
) -> (Option<Server>, SocketAddr) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = listener.local_addr().unwrap();
    let key = Arc::new(omsi_net::hostkey::HostKey::generate().unwrap());
    let source = ModSource {
        root: std::env::temp_dir().join("openomsi-no-test-content"),
        map: String::new(),
        bus: None,
        weather: None,
    };
    (serve_with_accept(listener, key, &source, accept), address)
}

#[test]
fn dropping_room_server_releases_its_listening_port() {
    let (server, address) = hosting();
    drop(server);
    let deadline = Instant::now() + Duration::from_secs(1);
    loop {
        if TcpListener::bind(address).is_ok() {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the old room still serves its TCP port"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn dropping_room_server_disconnects_existing_file_clients() {
    let (server, address) = hosting();
    let mut client = TcpStream::connect(address).unwrap();
    client
        .set_read_timeout(Some(Duration::from_millis(300)))
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(1);
    while server
        .as_ref()
        .unwrap()
        .state
        .connections
        .lock()
        .unwrap()
        .is_empty()
    {
        assert!(Instant::now() < deadline, "file client was not accepted");
        std::thread::sleep(Duration::from_millis(5));
    }
    drop(server);
    match client.read(&mut [0]) {
        Ok(0) => {}
        Err(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::ConnectionAborted
            ) => {}
        result => panic!("the old room kept a file connection alive: {result:?}"),
    }
}

#[test]
fn accept_errors_back_off_and_keep_the_room_server_alive() {
    use std::io::{Error, ErrorKind};

    let mut errors = [
        Error::from(ErrorKind::ConnectionAborted),
        Error::from(ErrorKind::ConnectionReset),
        Error::from(ErrorKind::Interrupted),
        Error::other("temporary file handle exhaustion"),
    ]
    .into_iter();
    let mut failed_at: Option<Instant> = None;
    let (server, address) = hosting_with_accept(move |listener| {
        if let Some(at) = failed_at.take() {
            assert!(
                at.elapsed() >= Duration::from_millis(20),
                "each failed accept must back off before retrying"
            );
        }
        match errors.next() {
            Some(error) => {
                failed_at = Some(Instant::now());
                Err(error)
            }
            None => listener.accept(),
        }
    });
    let server = server.unwrap();
    let _client = TcpStream::connect(address).unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    while server.state.connections.lock().unwrap().is_empty() {
        assert!(
            !server.worker.as_ref().unwrap().is_finished(),
            "the room server stopped after a transient accept error"
        );
        assert!(
            Instant::now() < deadline,
            "the room server did not accept a new client"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Loopback protocol regression: a valid secure session must reject a selected
/// bus outside the dedicated server's fleet. Ordinary LIST remains available,
/// but the client's selected path must not silently substitute it for LISTBUS.
#[test]
fn selected_bus_request_is_rejected_without_an_authorized_fleet() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = listener.local_addr().unwrap();
    let key = Arc::new(omsi_net::hostkey::HostKey::generate().unwrap());
    let session = key.session();
    let source = ModSource {
        root: std::env::temp_dir().join("openomsi-no-test-content"),
        map: String::new(),
        bus: None,
        weather: None,
    };
    let server = serve_with_accept(listener, key, &source, TcpListener::accept)
        .expect("local test server starts");
    let mut client = open_waiting(address, session, Duration::from_secs(10))
        .expect("client establishes an authenticated channel");
    let bus = server_fleet::hex_text("Vehicles/Unauthorized/test.bus");
    let error = request_mod_manifest(&mut client, &format!("LISTBUS {bus} -"))
        .expect_err("server must not provide a downloadable unauthorized bus");
    assert!(
        error.contains("fleet not configured")
            || error.contains("not in the dedicated server's vehicles list"),
        "unexpected rejection: {error}"
    );
    let ordinary =
        request_mod_manifest(&mut client, "LIST").expect("ordinary map-only LIST still works");
    assert!(
        ordinary.bus.is_empty(),
        "LIST must not smuggle a selected bus"
    );
    drop(client);
    drop(server);
}

/// A host whose list of files takes `making`, its connections served by `handle`; `old` is how
/// many of the first ones a host up to 0.3.62 answers (it knows a greeting of three words only).
fn busy_host(making: Duration, old: usize) -> (SocketAddr, u64) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = listener.local_addr().unwrap();
    let key = Arc::new(omsi_net::hostkey::HostKey::generate().unwrap());
    let session = key.session();
    let list = listing::Listing::new(false, move |_| {
        std::thread::sleep(making);
        let map = "maps/Test/global.cfg".to_string();
        (
            Manifest {
                map,
                ..Default::default()
            },
            Vec::new(),
        )
    });
    std::thread::spawn(move || {
        for (n, stream) in listener.incoming().flatten().enumerate() {
            let (list, key) = (list.clone(), key.clone());
            std::thread::spawn(move || {
                if n < old {
                    let mut line = String::new();
                    BufReader::new(&stream).read_line(&mut line).unwrap();
                    assert_eq!(line.split_whitespace().count(), 4);
                    (&stream).write_all(b"ERR not this session\n").unwrap();
                    return;
                }
                let fleet = Mutex::new(HashMap::new());
                let _ = handle(
                    stream,
                    &key,
                    &list,
                    &Default::default(),
                    &fleet,
                    Path::new("."),
                );
            });
        }
    });
    (address, session)
}

fn answer(conn: &mut Connection, request: &str) -> Result<Option<u64>, String> {
    writeln!(conn.1, "{request}").unwrap();
    conn.1.flush().unwrap();
    read_reply(&mut conn.2)
}

/// Who asks for a bus is answered while the host still makes the list of its files.
#[test]
fn a_bus_is_asked_for_while_the_host_makes_its_list() {
    let (host, session) = busy_host(Duration::from_secs(60), 0);
    let t0 = Instant::now();
    let mut conn = open_without_list(host, session, Duration::from_secs(5)).unwrap();
    let said = answer(&mut conn, "PIECE nothex 1").unwrap_err();
    assert!(said.contains(failure::says::NO_SUCH_FILE), "{said}");
    assert!(answer(&mut conn, "GET 0").is_err());
    assert!(t0.elapsed() < Duration::from_secs(1), "{:?}", t0.elapsed());
}

/// A game up to 0.3.62 that came through the gateway is greeted before the gateway closes its
/// silent stream, asks for its bus, and still gets the list once it is made.
#[test]
fn an_older_game_through_the_gateway_is_greeted_before_the_list_is_made() {
    let (host, session) = busy_host(Duration::from_secs(3), 0);
    let t0 = Instant::now();
    let mut conn = open_waiting(host, session, Duration::from_secs(10)).unwrap();
    assert!(t0.elapsed() < Duration::from_millis(2500), "{:?}", t0.elapsed());
    assert!(answer(&mut conn, "PIECE nothex 1").is_err());
    let list = request_mod_manifest(&mut conn, "LIST").unwrap();
    assert_eq!(list.map, "maps/Test/global.cfg");
}

/// A host up to 0.3.62 does not know the word for a bus: it is greeted as before.
#[test]
fn an_older_host_is_greeted_without_the_new_word() {
    let (host, session) = busy_host(Duration::ZERO, 1);
    let mut conn = open_without_list(host, session, Duration::from_secs(5)).unwrap();
    let list = request_mod_manifest(&mut conn, "LIST").unwrap();
    assert_eq!(list.map, "maps/Test/global.cfg");
}
