// SPDX-License-Identifier: GPL-3.0-only

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;

use keyring::mock::MockCredential;

use super::*;

const PROFILE: &str =
    r#"{"user_id":"user_one","name":"First","email":"first@example.test","passport_id":null}"#;
const TOKEN: &str = r#"{"access_token":"access","refresh_token":"rotated","expires_in":3600,"token_type":"Bearer"}"#;

fn fake_server(
    responses: Vec<(&'static str, &'static str, &'static str)>,
) -> (Url, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let origin = Url::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
    let task = std::thread::spawn(move || {
        for (expected, status, body) in responses {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut request = BufReader::new(&mut stream);
            let mut line = String::new();
            request.read_line(&mut line).unwrap();
            assert!(line.starts_with(expected), "{line}");
            let mut length = 0;
            loop {
                line.clear();
                request.read_line(&mut line).unwrap();
                if line == "\r\n" {
                    break;
                }
                if let Some((name, value)) = line.split_once(':')
                    && name.eq_ignore_ascii_case("content-length")
                {
                    length = value.trim().parse().unwrap();
                }
            }
            request.read_exact(&mut vec![0; length]).unwrap();
            write!(stream, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        }
    });
    (origin, task)
}

fn worker(origin: Url) -> Worker {
    let mut worker = Worker::new(
        Config {
            issuer: origin.clone(),
            api: origin.clone(),
            manage: origin,
            client: "fixture".into(),
        },
        "test",
        Arc::default(),
    );
    worker.entry = Some(keyring::Entry::new_with_credential(Box::new(
        MockCredential::default(),
    )));
    worker
}

fn seed(worker: &Worker) {
    let saved = Saved {
        refresh: "original".into(),
        profile: Some(serde_json::from_str(PROFILE).unwrap()),
        entitlements: Vec::new(),
    };
    worker
        .entry
        .as_ref()
        .unwrap()
        .set_password(&serde_json::to_string(&saved).unwrap())
        .unwrap();
}

#[test]
fn restores_refreshes_and_signs_out_with_secure_storage() {
    let (origin, task) = fake_server(vec![
        ("POST /oauth/token ", "200 OK", TOKEN),
        ("GET /api/v1/account ", "200 OK", PROFILE),
        ("POST /api/v1/account/revoke ", "204 No Content", ""),
    ]);
    let mut worker = worker(origin);
    seed(&worker);
    worker.restore();
    assert!(worker.view.lock().unwrap().status == Status::SignedIn);
    assert_eq!(worker.saved.as_ref().unwrap().refresh, "rotated");
    worker.sign_out();
    assert!(worker.view.lock().unwrap().status == Status::SignedOut);
    assert!(worker.view.lock().unwrap().profile.is_none());
    assert!(matches!(
        worker.entry.as_ref().unwrap().get_password(),
        Err(keyring::Error::NoEntry)
    ));
    assert!(worker.access.is_none());
    task.join().unwrap();
}

#[test]
fn temporary_outages_preserve_cached_identity_but_revocation_clears_it() {
    for (status, body, expected) in [
        ("503 Service Unavailable", "{}", Status::Offline),
        (
            "400 Bad Request",
            r#"{"error":"invalid_grant"}"#,
            Status::Reauthenticate,
        ),
    ] {
        let (origin, task) = fake_server(vec![("POST /oauth/token ", status, body)]);
        let mut worker = worker(origin);
        seed(&worker);
        worker.restore();
        let view = worker.view.lock().unwrap();
        assert!(view.status == expected);
        assert_eq!(view.profile.is_some(), expected == Status::Offline);
        task.join().unwrap();
    }
}

#[test]
fn concurrent_sign_in_requests_enqueue_one_attempt() {
    let (commands, receiver) = mpsc::channel();
    let account = Account {
        commands,
        view: Arc::default(),
        cancel: Arc::default(),
        manage: Url::parse("https://example.test").unwrap(),
    };
    account.sign_in();
    assert!(matches!(receiver.try_recv(), Ok(Command::SignIn)));
    account.sign_in();
    assert!(receiver.try_recv().is_err());
    assert!(account.view().status == Status::SigningIn);
    account.cancel();
    assert!(account.cancel.load(Ordering::Relaxed));
}

#[test]
fn rejected_access_is_refreshed_once_before_reauthentication() {
    let (origin, task) = fake_server(vec![
        ("GET /api/v1/account ", "401 Unauthorized", "{}"),
        ("POST /oauth/token ", "200 OK", TOKEN),
        ("GET /api/v1/account ", "401 Unauthorized", "{}"),
    ]);
    let mut worker = worker(origin);
    worker.saved = Some(Saved {
        refresh: "original".into(),
        profile: None,
        entitlements: Vec::new(),
    });
    worker.access = Some(("expired".into(), Instant::now() + Duration::from_secs(60)));
    worker.check();
    assert!(worker.view.lock().unwrap().status == Status::Reauthenticate);
    assert!(worker.access.is_none());
    assert!(worker.saved.is_none());
    task.join().unwrap();
}

#[test]
fn account_switch_replaces_cached_identity_and_never_links_another_users_response() {
    const SECOND: &str = r#"{"user_id":"user_two","name":"Second","email":"second@example.test","passport_id":null}"#;
    let (origin, task) = fake_server(vec![
        ("POST /oauth/token ", "200 OK", TOKEN),
        ("GET /api/v1/account ", "200 OK", SECOND),
        ("POST /api/v1/passport/link ", "200 OK", PROFILE),
    ]);
    let mut worker = worker(origin);
    seed(&worker);
    worker.restore();
    worker.link("a24979dd-fe0b-4c9b-b200-14813e0150ab");
    let view = worker.view.lock().unwrap();
    let profile = view.profile.as_ref().unwrap();
    assert_eq!(profile.user_id, "user_two");
    assert_eq!(profile.email, "second@example.test");
    assert!(profile.passport_id.is_none());
    assert!(view.entitlements.is_empty());
    task.join().unwrap();
}

#[test]
fn completing_sign_in_and_sign_out_preserves_the_local_profile() {
    let (origin, task) = fake_server(vec![
        ("POST /oauth/token ", "200 OK", TOKEN),
        ("GET /api/v1/account ", "200 OK", PROFILE),
        ("POST /api/v1/account/revoke ", "204 No Content", ""),
    ]);
    let mut worker = worker(origin);
    let mut state = crate::app::AppState::new(Some("elaris://settings"));
    let (commands, receiver) = mpsc::channel();
    state.account = Some(Arc::new(Account {
        view: worker.view.clone(),
        cancel: Arc::default(),
        commands,
        manage: Url::parse("https://example.test").unwrap(),
    }));
    let local_passport = state.local_passport_id();
    let tab = state.browser.active_tab().unwrap().id();
    worker
        .exchange([
            ("grant_type", "authorization_code"),
            ("code", "fixture-code"),
            ("code_verifier", "fixture-verifier"),
            ("redirect_uri", "http://127.0.0.1:1234/callback"),
        ])
        .ok()
        .unwrap();
    worker.check();

    state.account.as_ref().unwrap().sign_out();
    assert!(state.account.as_ref().unwrap().view().profile.is_none());
    assert!(matches!(receiver.try_recv(), Ok(Command::SignOut)));
    worker.sign_out();
    assert_eq!(state.browser.active_tab().unwrap().id(), tab);
    assert_eq!(state.local_passport_id(), local_passport);
    task.join().unwrap();
}
