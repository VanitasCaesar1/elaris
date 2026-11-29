// SPDX-License-Identifier: GPL-3.0-only

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};
use url::Url;

const CALLBACK: &str = "/callback";
const TIMEOUT: Duration = Duration::from_secs(180);

fn random() -> Result<String, &'static str> {
    let mut entropy = [0; 32];
    getrandom::fill(&mut entropy).map_err(|_| "Could not start secure sign-in.")?;
    Ok(URL_SAFE_NO_PAD.encode(entropy))
}

pub(super) fn authorize(
    issuer: &Url,
    client: &str,
    cancel: &AtomicBool,
) -> Result<(String, String, String), &'static str> {
    authorize_with(issuer, client, cancel, TIMEOUT, |url| {
        open::that_detached(url.as_str()).map_err(|_| "Could not open the system browser.")
    })
}

fn authorize_with(
    issuer: &Url,
    client: &str,
    cancel: &AtomicBool,
    timeout: Duration,
    launch: impl FnOnce(&Url) -> Result<(), &'static str>,
) -> Result<(String, String, String), &'static str> {
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .and_then(|listener| {
            listener.set_nonblocking(true)?;
            Ok(listener)
        })
        .map_err(|_| "Could not open the local sign-in callback.")?;
    let port = listener
        .local_addr()
        .map_err(|_| "Could not start sign-in.")?
        .port();
    let redirect = format!("http://127.0.0.1:{port}{CALLBACK}");
    let verifier = random()?;
    let state = random()?;
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(&verifier));
    let mut url = issuer.clone();
    url.set_path("/oauth/authorize");
    url.query_pairs_mut().extend_pairs([
        ("response_type", "code"),
        ("client_id", client),
        ("redirect_uri", &redirect),
        ("scope", "profile email offline_access"),
        ("state", &state),
        ("code_challenge", &challenge),
        ("code_challenge_method", "S256"),
    ]);
    launch(&url)?;
    let deadline = Instant::now() + timeout;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("Sign-in cancelled.");
        }
        if Instant::now() >= deadline {
            return Err("Sign-in expired. Please try again.");
        }
        match listener.accept() {
            Ok((mut stream, _)) => {
                // Bound the entire request, including a peer sending one byte at a time.
                let request_deadline = Instant::now() + Duration::from_secs(1);
                let _ = stream.set_read_timeout(Some(Duration::from_millis(100)));
                let _ = stream.set_write_timeout(Some(Duration::from_millis(100)));
                let mut request = Vec::new();
                let mut buffer = [0; 1024];
                while request.len() < 8192 && Instant::now() < request_deadline {
                    let Ok(n) = stream.read(&mut buffer) else {
                        break;
                    };
                    if n == 0 {
                        break;
                    }
                    request.extend_from_slice(&buffer[..n]);
                    if request.windows(4).any(|bytes| bytes == b"\r\n\r\n") {
                        break;
                    }
                }
                let outcome = (Instant::now() < deadline && !cancel.load(Ordering::Relaxed))
                    .then(|| std::str::from_utf8(&request).ok())
                    .flatten()
                    .and_then(|request| callback(request, &redirect, issuer, &state));
                let (status, body) = match &outcome {
                    Some(Ok(_)) => ("200 OK", "Return to Elaris to finish signing in."),
                    Some(Err(())) => ("200 OK", "Sign-in was declined. Return to Elaris."),
                    None => (
                        "400 Bad Request",
                        "This callback did not match the sign-in request.",
                    ),
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Type: text/plain\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                );
                if let Some(outcome) = outcome {
                    // The listener is consumed before the code can be exchanged again.
                    return outcome
                        .map(|code| (code, verifier, redirect))
                        .map_err(|()| "Sign-in was declined.");
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(_) => return Err("The local sign-in callback closed."),
        }
    }
}

fn callback(
    request: &str,
    redirect: &str,
    issuer: &Url,
    expected: &str,
) -> Option<Result<String, ()>> {
    let (headers, _) = request.split_once("\r\n\r\n")?;
    let mut lines = headers.lines();
    let line = lines.next()?;
    let target = line.strip_prefix("GET ")?.strip_suffix(" HTTP/1.1")?;
    let (path, query) = target.split_once('?')?;
    if path != CALLBACK {
        return None;
    }
    let host = redirect.strip_prefix("http://")?.strip_suffix(CALLBACK)?;
    let mut hosts = lines.filter_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("host").then_some(value.trim())
    });
    if hosts.next() != Some(host) || hosts.next().is_some() {
        return None;
    }
    let mut fields = std::collections::HashMap::new();
    for (name, value) in url::form_urlencoded::parse(query.as_bytes()) {
        if fields.insert(name, value).is_some() {
            return None;
        }
    }
    if fields.get("state")?.as_ref() != expected
        || fields.get("iss").is_some_and(|value| {
            value.trim_end_matches('/') != issuer.as_str().trim_end_matches('/')
        })
    {
        return None;
    }
    match (fields.remove("code"), fields.remove("error")) {
        (Some(code), None) if !code.is_empty() => Some(Ok(code.into_owned())),
        (None, Some(_)) => Some(Err(())),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn callback_requires_exact_origin_path_and_state() {
        let issuer = Url::parse("https://accounts.example.com").unwrap();
        let parse = |target, host| {
            callback(
                &format!("GET {target} HTTP/1.1\r\nHost: {host}\r\n\r\n"),
                "http://127.0.0.1:1234/callback",
                &issuer,
                "correct",
            )
        };
        assert_eq!(
            parse("/callback?state=correct&code=a", "127.0.0.1:1234"),
            Some(Ok("a".into()))
        );
        for target in [
            "/callback?state=wrong&code=a",
            "/callback?state=correct&code=a&code=b",
            "/callback?state=correct&code=a&iss=https://wrong.test",
            "/other?state=correct&code=a",
        ] {
            assert_eq!(parse(target, "127.0.0.1:1234"), None);
        }
        assert_eq!(parse("/callback?state=correct&code=a", "evil.test"), None);
        assert_eq!(
            parse(
                "/callback?state=correct&error=access_denied",
                "127.0.0.1:1234"
            ),
            Some(Err(()))
        );
    }
    #[test]
    fn listener_accepts_one_callback_and_closes() {
        let issuer = Url::parse("https://accounts.example.com").unwrap();
        let (code, verifier, redirect) = authorize_with(
            &issuer, "client", &AtomicBool::new(false), Duration::from_secs(2), |url| {
                let params: std::collections::HashMap<_, _> = url.query_pairs().into_owned().collect();
                let redirect = Url::parse(&params["redirect_uri"]).unwrap();
                let port = redirect.port().unwrap();
                let mut socket = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
                write!(socket, "GET /callback?state={}&code=one-time HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n", params["state"]).unwrap();
                assert_eq!(params["code_challenge_method"], "S256");
                assert_eq!(params["code_challenge"].len(), 43);
                Ok(())
            }).unwrap();
        assert_eq!(code, "one-time");
        assert_eq!(verifier.len(), 43);
        assert!(
            std::net::TcpStream::connect((
                "127.0.0.1",
                Url::parse(&redirect).unwrap().port().unwrap()
            ))
            .is_err()
        );
    }

    #[test]
    fn listener_expires_and_can_be_cancelled() {
        let issuer = Url::parse("https://accounts.example.com").unwrap();
        for (cancelled, expected) in [
            (true, "Sign-in cancelled."),
            (false, "Sign-in expired. Please try again."),
        ] {
            let result = authorize_with(
                &issuer,
                "client",
                &AtomicBool::new(cancelled),
                Duration::ZERO,
                |_| Ok(()),
            );
            assert_eq!(result.unwrap_err(), expected);
        }
    }
}
