use axum::{http::StatusCode, routing::get, Json, Router};
use orbitra_rail_common::{Health, HealthResponse};
use std::net::{IpAddr, SocketAddr};

fn timestamp() -> String {
    let output = std::process::Command::new("date")
        .args(["-u", "+%Y-%m-%dT%H:%M:%SZ"])
        .output()
        .expect("system date command");
    assert!(output.status.success(), "system date failed");
    String::from_utf8(output.stdout).expect("timestamp in UTF-8").trim().to_owned()
}

async fn health() -> Json<HealthResponse> {
    Json(HealthResponse { status: Health::Ok, checked_at: timestamp() })
}

async fn ready() -> (StatusCode, Json<HealthResponse>) {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(HealthResponse { status: Health::Degraded, checked_at: timestamp() }),
    )
}

fn local_bind(mode: &str, slot: &str, container: bool) -> Result<SocketAddr, &'static str> {
    if mode != "LOCAL" {
        return Err("the foundation supports only ORBITRA_MODE=LOCAL");
    }
    let slot: u16 = slot.parse().map_err(|_| "invalid ORBITRA_SLOT")?;
    if slot > 8 {
        return Err("ORBITRA_SLOT must be 0 through 8");
    }
    let bind = if container {
        SocketAddr::new(IpAddr::from([0, 0, 0, 0]), 8080)
    } else {
        SocketAddr::new(IpAddr::from([127, 0, 0, 1]), 8080 + slot)
    };
    Ok(bind)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let bind = local_bind(
        &std::env::var("ORBITRA_MODE").unwrap_or_else(|_| "LOCAL".into()),
        &std::env::var("ORBITRA_SLOT").unwrap_or_else(|_| "0".into()),
        std::env::var("ORBITRA_CONTAINER").as_deref() == Ok("1"),
    )?;
    let listener = tokio::net::TcpListener::bind(bind).await?;
    let app = Router::new().route("/healthz", get(health)).route("/readyz", get(ready));
    axum::serve(listener, app).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_accepts_local_slots() {
        assert_eq!(local_bind("LOCAL", "8", false).unwrap().port(), 8088);
        assert!(local_bind("LOCAL", "9", false).is_err());
        assert!(local_bind("TESTNET", "1", true).is_err());
    }
}
