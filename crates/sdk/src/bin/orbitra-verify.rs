//! `orbitra-verify offline <bundle.json> --now <RFC3339Z>` checks bundle integrity only.
//! `orbitra-verify recheck <bundle.json> <https://endpoint>...` asks endpoints fresh.
//! Plain http is accepted for loopback hosts only.
//! Authenticate with `ORBITRA_SESSION` (the `__Host-orbitra` cookie value) and
//! `ORBITRA_SESSION_ORIGIN`; the session is sent to that origin only.
//! Exit: 0 ok/confirmed, 1 findings/conflict, 2 usage or bad bundle, 3 pending/unknown.
use std::process::ExitCode;
use std::time::Duration;

use orbitra_sdk::verify::{parse_bundle, recheck_receipt, verify_receipt, RecheckOutcome};
use orbitra_sdk::{HttpMethod, HttpRequest, HttpResponse, OrbitraError, Transport};
use reqwest::header::{HeaderValue, COOKIE};

/// GET only. The SDK client has already refused non-loopback http.
struct Http {
    client: reqwest::blocking::Client,
    // shortcut: one session for one origin; take one per origin if independent endpoints need auth.
    session: Option<(String, String)>,
}

impl Http {
    fn new(session: Option<(String, String)>) -> Result<Self, reqwest::Error> {
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(10))
            // A redirect or an env proxy must never carry the session elsewhere.
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .build()?;
        Ok(Self { client, session })
    }
}

impl Transport for Http {
    fn send(&self, req: HttpRequest) -> Result<HttpResponse, OrbitraError> {
        let down = |m: &str| OrbitraError::unavailable(m.to_owned());
        if req.method != HttpMethod::Get {
            return Err(down("only GET is supported"));
        }
        let mut get = self
            .client
            .get(&req.url)
            .header("accept", "application/json");
        if let Some((origin, value)) = &self.session {
            let prefix = format!("{}/", origin.trim_end_matches('/'));
            if req.url.starts_with(&prefix) {
                let mut cookie = HeaderValue::from_str(&format!("__Host-orbitra={value}"))
                    .map_err(|_| down("invalid session value"))?;
                cookie.set_sensitive(true);
                get = get.header(COOKIE, cookie);
            }
        }
        let res = get.send().map_err(|_| down("request failed"))?;
        let status = res.status().as_u16();
        let body = res.text().map_err(|_| down("read failed"))?;
        Ok(HttpResponse {
            status,
            headers: Default::default(),
            body,
        })
    }
}

fn main() -> ExitCode {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let usage = || {
        eprintln!("usage: orbitra-verify offline <bundle.json> --now <ts> | recheck <bundle.json> <https://endpoint>...");
        ExitCode::from(2)
    };
    let (Some(cmd), Some(file)) = (a.first(), a.get(1)) else {
        return usage();
    };
    let bundle = match std::fs::read_to_string(file)
        .map_err(|e| e.to_string())
        .and_then(|r| parse_bundle(&r).map_err(|e| e.to_string()))
    {
        Ok(b) => b,
        Err(e) => {
            println!("BUNDLE_INVALID {e}");
            return ExitCode::from(2);
        }
    };
    match (cmd.as_str(), &a[2..]) {
        ("offline", [flag, now]) if flag == "--now" => {
            let r = verify_receipt(&bundle, now);
            for f in &r.findings {
                println!("FINDING {} {}", f.code, f.detail);
            }
            println!(
                "current_finality NOT_ESTABLISHED (offline); integrity_ok={}",
                r.integrity_ok()
            );
            ExitCode::from(u8::from(!r.integrity_ok()))
        }
        ("recheck", eps) if !eps.is_empty() => {
            let env = |k| std::env::var(k).ok().filter(|v| !v.is_empty());
            let session = env("ORBITRA_SESSION_ORIGIN").zip(env("ORBITRA_SESSION"));
            let Ok(http) = Http::new(session) else {
                eprintln!("cannot initialise TLS");
                return ExitCode::from(3);
            };
            let r = recheck_receipt(&bundle, eps, &http);
            for e in &r.endpoints {
                println!("ENDPOINT {} {:?} {}", e.endpoint, e.outcome, e.code);
            }
            println!("outcome {:?}", r.outcome);
            ExitCode::from(match r.outcome {
                RecheckOutcome::Confirmed => 0,
                RecheckOutcome::Conflict => 1,
                _ => 3,
            })
        }
        _ => usage(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[test]
    fn session_reaches_only_its_origin() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let origin = format!("http://{}", listener.local_addr().expect("addr"));
        let server = std::thread::spawn(move || {
            let mut seen = Vec::new();
            for _ in 0..2 {
                let (mut s, _) = listener.accept().expect("accept");
                let mut buf = [0u8; 4096];
                let n = s.read(&mut buf).expect("read");
                seen.push(String::from_utf8_lossy(&buf[..n]).to_lowercase());
                s.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\n{}")
                    .expect("write");
            }
            seen
        });
        let get = |session_origin: &str| {
            let http =
                Http::new(Some((session_origin.to_owned(), "s3cret".to_owned()))).expect("client");
            let res = http
                .send(HttpRequest {
                    method: HttpMethod::Get,
                    url: format!("{origin}/x"),
                    headers: Default::default(),
                    body: None,
                })
                .expect("send");
            assert_eq!(res.status, 200);
        };
        get(&origin);
        get("https://other.example");
        let seen = server.join().expect("server");
        assert!(seen[0].contains("cookie: __host-orbitra=s3cret"));
        assert!(!seen[1].contains("s3cret"));
        assert!(
            orbitra_sdk::Client::new("http://other.example", Http::new(None).expect("client"))
                .is_err()
        );
    }
}
