//! `orbitra-verify offline <bundle.json> --now <RFC3339Z>` checks bundle integrity only.
//! `orbitra-verify recheck <bundle.json> <http://endpoint>...` asks endpoints fresh.
//! Exit: 0 ok/confirmed, 1 findings/conflict, 2 usage or bad bundle, 3 pending/unknown.
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::process::ExitCode;
use std::time::Duration;

use orbitra_sdk::verify::{parse_bundle, recheck_receipt, verify_receipt, RecheckOutcome};
use orbitra_sdk::{HttpMethod, HttpRequest, HttpResponse, OrbitraError, Transport};

/// Plain-HTTP GET only (no TLS). https endpoints fail as unavailable, i.e. UNKNOWN.
struct Http;

impl Transport for Http {
    fn send(&self, req: HttpRequest) -> Result<HttpResponse, OrbitraError> {
        let down = |m: &str| OrbitraError::unavailable(m.to_owned());
        let rest = req
            .url
            .strip_prefix("http://")
            .ok_or_else(|| down("only http:// is supported"))?;
        let (host, path) = rest
            .split_once('/')
            .map_or((rest, "/".to_owned()), |(h, p)| (h, format!("/{p}")));
        if req.method != HttpMethod::Get {
            return Err(down("only GET is supported"));
        }
        let t = Duration::from_secs(10);
        let addr = host
            .to_socket_addrs()
            .ok()
            .and_then(|mut a| a.next())
            .ok_or_else(|| down("resolve failed"))?;
        let mut s = TcpStream::connect_timeout(&addr, t).map_err(|_| down("connect failed"))?;
        s.set_read_timeout(Some(t)).ok();
        s.set_write_timeout(Some(t)).ok();
        // HTTP/1.0 keeps the response un-chunked.
        write!(
            s,
            "GET {path} HTTP/1.0\r\nHost: {host}\r\nAccept: application/json\r\n\r\n"
        )
        .map_err(|_| down("write failed"))?;
        let mut raw = String::new();
        s.read_to_string(&mut raw)
            .map_err(|_| down("read failed"))?;
        let (head, body) = raw
            .split_once("\r\n\r\n")
            .ok_or_else(|| down("malformed response"))?;
        let status = head
            .split_whitespace()
            .nth(1)
            .and_then(|c| c.parse().ok())
            .ok_or_else(|| down("malformed status"))?;
        Ok(HttpResponse {
            status,
            headers: Default::default(),
            body: body.to_owned(),
        })
    }
}

fn main() -> ExitCode {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let usage = || {
        eprintln!("usage: orbitra-verify offline <bundle.json> --now <ts> | recheck <bundle.json> <http://endpoint>...");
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
            let r = recheck_receipt(&bundle, eps, &Http);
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
