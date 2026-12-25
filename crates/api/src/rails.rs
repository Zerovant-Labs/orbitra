use crate::auth::{
    base64_decode, base64_encode, format_utc_rfc3339, hex_lower, hex_prefixed, ApiError,
};
use crate::treasury::{
    parse_evm_bytes, BackendConfig, IntentAggregate, TreasuryRow, ORBAX_ASSET_ID,
    ORBLZ_DEST_ASSET_ID, ORBLZ_SOURCE_ASSET_ID, SEPOLIA_USDC_ASSET_ID, STELLAR_USDC_ASSET_ID,
};
use axum::http::StatusCode;
use orbitra_rail_axelar::command::{
    encode_its_hub_transfer_payload, hex_encode_prefixed as axelar_hex_prefixed,
    parse_hex32 as axelar_parse_hex32, AXELAR_STELLAR_CHAIN, ORBAX_DECIMALS,
};
use orbitra_rail_axelar::observe::compute_command_id as axelar_command_id;
use orbitra_rail_axelar::registration::ManagerVerificationReport;
use orbitra_rail_axelar::rpc::{AxelarRpcConfig, LiveItsRail, DEFAULT_AXELARSCAN_TESTNET_URL};
use orbitra_rail_axelar::{ItsPrepareFixtureParams, ItsRail};
use orbitra_rail_cctp::message::CctpError;
use orbitra_rail_cctp::message::{
    base64_encode as cctp_b64, decode_stellar_strkey, hex_encode_prefixed as cctp_hex_prefixed,
    parse_evm_address_hex, stellar_testnet_network_hash, StellarAddressKind, SEPOLIA_DOMAIN,
    SEPOLIA_MESSENGER, STANDARD_MIN_FINALITY_THRESHOLD, STELLAR_FORWARDER, STELLAR_MESSENGER,
    STELLAR_TESTNET_DOMAIN, STELLAR_USDC_SAC,
};
use orbitra_rail_cctp::prepare::{
    intent_digest, prepare_burn_once, prepare_funding, OutboundBurnConfig, PrepareFundingParams,
    RecordedBurn,
};
use orbitra_rail_cctp::rpc::{
    CctpRpcConfig, LiveCircleRail, DEFAULT_IRIS_SANDBOX_URL, DEFAULT_SOROBAN_TESTNET_RPC,
};
use orbitra_rail_common::{
    Action, AttemptState, CapacityStatus, DepositCapacity, ErrorCode, EvidenceLevel, NetworkId,
    Phase, Prepared, Quote, QuoteRequest, RailV1, RouteCapability, RouteId,
};
use orbitra_rail_layerzero::packet::{
    hex_encode_prefixed as lz_hex_prefixed, OftMessagingFee, OftRouteConfig,
};
use orbitra_rail_layerzero::rpc::{LayerZeroRpcConfig, LiveOftRail, DEFAULT_LZ_SCAN_SANDBOX_URL};
use orbitra_rail_layerzero::OftRail;
use std::collections::BTreeSet;
use std::time::Duration;
use stellar_xdr::curr::{
    Int128Parts, InvokeContractArgs, Limits, ReadXdr, ScAddress, ScSymbol, ScVal,
    SorobanAuthorizationEntry, SorobanAuthorizedFunction, SorobanAuthorizedInvocation,
    SorobanCredentials, WriteXdr,
};

pub const DEFAULT_LOCAL_VAULT_EVM: [u8; 20] = [0x22; 20];
pub const DEFAULT_LZ_ENDPOINT_STELLAR: &str =
    "CALTBA5S6GRJEHAXFP45LGGLKWWAF7HTZCPNUBUJF2HWWRRLQNV35AIV";
pub const DEFAULT_AXELAR_ITS_STELLAR: &str =
    "CC7LAC4S7KAPIM26WKWFSOXWLNLSG7EXTC2EVY2H2UPKSTX3Z2A7M5YP";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiRailConfig {
    pub mode: String,
    pub routes_enabled: BTreeSet<String>,
    pub soroban_rpc_url: String,
    pub sepolia_rpc_url: String,
    pub iris_base_url: String,
    pub lz_scan_base_url: String,
    pub axelarscan_base_url: String,
    pub vault_evm: [u8; 20],
    pub lz_oft_contract: String,
    pub lz_stellar_endpoint: String,
    pub lz_sepolia_oft: [u8; 20],
    pub axelar_its_gateway: String,
    pub axelar_token_id: [u8; 32],
    /// Registered ORBAX identity from operator env; None keeps ITS observation unproven.
    pub axelar_registration: Option<ManagerVerificationReport>,
    pub axelar_epoch: [u8; 32],
    pub funding_source_eoa: String,
    pub live_probe_routes: bool,
    pub live_verified_routes: BTreeSet<String>,
    pub r3_policy_wasm_hash: Option<[u8; 32]>,
    pub r3_default_rails: Vec<String>,
}

impl Default for ApiRailConfig {
    fn default() -> Self {
        let mut vault_evm = DEFAULT_LOCAL_VAULT_EVM;
        if let Ok(raw) = std::env::var("ORBITRA_VAULT_EVM") {
            if let Some(parsed) = env_evm_bytes(&raw) {
                if parsed != [0u8; 20] {
                    vault_evm = parsed;
                }
            }
        }
        let lz_oft_contract = std::env::var("ORBITRA_LZ_OFT_CONTRACT")
            .unwrap_or_default()
            .trim()
            .to_owned();
        let lz_stellar_endpoint = std::env::var("ORBITRA_LZ_ENDPOINT")
            .ok()
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| DEFAULT_LZ_ENDPOINT_STELLAR.to_owned());
        let lz_sepolia_oft = std::env::var("ORBITRA_LZ_SEPOLIA_OFT")
            .ok()
            .and_then(|v| env_evm_bytes(&v))
            .unwrap_or([0u8; 20]);
        let axelar_its_gateway = std::env::var("ORBITRA_AXELAR_ITS_CONTRACT")
            .ok()
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| DEFAULT_AXELAR_ITS_STELLAR.to_owned());
        let axelar_token_id = std::env::var("ORBITRA_AXELAR_TOKEN_ID")
            .ok()
            .and_then(|v| axelar_parse_hex32(v.trim()).ok())
            .unwrap_or([0u8; 32]);
        let env32 = |k: &str| {
            std::env::var(k)
                .ok()
                .and_then(|v| axelar_parse_hex32(v.trim()).ok())
        };
        let env20 = |k: &str| std::env::var(k).ok().and_then(|v| env_evm_bytes(&v));
        let axelar_epoch = env32("ORBITRA_AXELAR_EPOCH").unwrap_or([0u8; 32]);
        let axelar_registration = match (
            env32("ORBITRA_AXELAR_SALT"),
            env32("ORBITRA_AXELAR_STELLAR_TOKEN"),
            env32("ORBITRA_AXELAR_STELLAR_MANAGER"),
            env20("ORBITRA_AXELAR_SEPOLIA_TOKEN"),
            env20("ORBITRA_AXELAR_SEPOLIA_MANAGER"),
        ) {
            (Some(salt), Some(stellar_token), Some(stellar_manager), Some(st), Some(sm))
                if axelar_token_id != [0u8; 32] =>
            {
                Some(ManagerVerificationReport {
                    token_id: axelar_token_id,
                    salt,
                    stellar_token,
                    stellar_manager,
                    sepolia_token: st,
                    sepolia_manager: sm,
                })
            }
            _ => None,
        };
        let funding_source_eoa = std::env::var("ORBITRA_FUNDING_EOA")
            .unwrap_or_default()
            .trim()
            .to_owned();
        let live_probe_routes = std::env::var("ORBITRA_LIVE_CAPABILITY_PROBE")
            .as_deref()
            .is_ok_and(|v| v.trim() == "1");
        let live_verified_routes = std::env::var("ORBITRA_LIVE_VERIFIED_ROUTES")
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .collect();
        let r3_policy_wasm_hash = std::env::var("ORBITRA_R3_POLICY_WASM_HASH")
            .ok()
            .and_then(|v| {
                let s = v.trim();
                let raw = s.strip_prefix("0x").unwrap_or(s);
                if raw.len() != 64 {
                    return None;
                }
                let prefixed = format!("0x{}", raw.to_ascii_lowercase());
                axelar_parse_hex32(&prefixed).ok()
            });
        let r3_default_rails = std::env::var("ORBITRA_R3_DEFAULT_RAILS")
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .collect();

        Self {
            mode: "LOCAL".to_owned(),
            routes_enabled: BTreeSet::new(),
            soroban_rpc_url: std::env::var("ORBITRA_SOROBAN_RPC_URL")
                .ok()
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| DEFAULT_SOROBAN_TESTNET_RPC.to_owned()),
            sepolia_rpc_url: std::env::var("ORBITRA_SEPOLIA_RPC_URL")
                .unwrap_or_default()
                .trim()
                .to_owned(),
            iris_base_url: std::env::var("ORBITRA_IRIS_URL")
                .ok()
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| DEFAULT_IRIS_SANDBOX_URL.to_owned()),
            lz_scan_base_url: std::env::var("ORBITRA_LZ_SCAN_URL")
                .ok()
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| DEFAULT_LZ_SCAN_SANDBOX_URL.to_owned()),
            axelarscan_base_url: std::env::var("ORBITRA_AXELARSCAN_URL")
                .ok()
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| DEFAULT_AXELARSCAN_TESTNET_URL.to_owned()),
            vault_evm,
            lz_oft_contract,
            lz_stellar_endpoint,
            lz_sepolia_oft,
            axelar_its_gateway,
            axelar_token_id,
            axelar_registration,
            axelar_epoch,
            funding_source_eoa,
            live_probe_routes,
            live_verified_routes,
            r3_policy_wasm_hash,
            r3_default_rails,
        }
    }
}

/// Operators paste checksummed addresses; the wire parser accepts lowercase only.
fn env_evm_bytes(raw: &str) -> Option<[u8; 20]> {
    parse_evm_bytes(&raw.trim().to_ascii_lowercase())
}

/// TESTNET startup gate: `ApiRailConfig::default` replaces an unreadable value with a fixture or
/// zero, so a missing or malformed one must stop the process instead.
pub fn check_testnet_env(get: &dyn Fn(&str) -> Option<String>) -> Result<(), String> {
    let set = |k: &str| get(k).filter(|v| !v.trim().is_empty());
    let evm = |k: &str, v: &str| match env_evm_bytes(v) {
        Some(a) if a != [0u8; 20] => Ok(()),
        _ => Err(format!("{k} is not a non-zero EVM address")),
    };
    for k in ["ORBITRA_VAULT_EVM", "ORBITRA_REFERENCE_DEPOSIT_EVM"] {
        evm(
            k,
            &set(k).ok_or_else(|| format!("{k} is required in TESTNET mode"))?,
        )?;
    }
    for k in [
        "ORBITRA_LZ_SEPOLIA_OFT",
        "ORBITRA_AXELAR_SEPOLIA_TOKEN",
        "ORBITRA_AXELAR_SEPOLIA_MANAGER",
    ] {
        if let Some(v) = set(k) {
            evm(k, &v)?;
        }
    }
    for k in [
        "ORBITRA_AXELAR_TOKEN_ID",
        "ORBITRA_AXELAR_EPOCH",
        "ORBITRA_AXELAR_SALT",
        "ORBITRA_AXELAR_STELLAR_TOKEN",
        "ORBITRA_AXELAR_STELLAR_MANAGER",
    ] {
        if set(k).is_some_and(|v| axelar_parse_hex32(v.trim()).is_err()) {
            return Err(format!("{k} is not a 32-byte hex value"));
        }
    }
    let k = "ORBITRA_R3_POLICY_WASM_HASH";
    if set(k).is_some_and(|v| {
        let v = v.trim();
        let raw = v.strip_prefix("0x").unwrap_or(v);
        raw.len() != 64 || !raw.bytes().all(|b| b.is_ascii_hexdigit())
    }) {
        return Err(format!("{k} is not a 32-byte hex value"));
    }
    Ok(())
}

pub fn route_id_str(route: &RouteId) -> &'static str {
    match route {
        RouteId::CctpStellarSepoliaUsdcV1 => "cctp-stellar-sepolia-usdc-v1",
        RouteId::CctpSepoliaStellarUsdcV1 => "cctp-sepolia-stellar-usdc-v1",
        RouteId::OftStellarSepoliaOrblzV1 => "oft-stellar-sepolia-orblz-v1",
        RouteId::ItsStellarSepoliaOrbaxV1 => "its-stellar-sepolia-orbax-v1",
    }
}

pub fn stellar_testnet_passphrase_hash() -> [u8; 32] {
    stellar_testnet_network_hash()
}

pub fn is_route_live_enabled(cfg: &BackendConfig, route: &RouteId) -> bool {
    cfg.rails.mode == "TESTNET" && cfg.rails.routes_enabled.contains(route_id_str(route))
}

/// `cfg` with the Sepolia vault and reference deposit of this treasury's own CCTP rail. The
/// configured pair stays only where the chain names none; an unreadable chain fails closed.
pub async fn config_for_treasury(cfg: &BackendConfig, treasury: &str) -> Option<BackendConfig> {
    let mut cfg = cfg.clone();
    if cfg.rails.mode == "TESTNET" {
        let found = orbitra_rail_cctp::rpc::treasury_vault(
            &cfg.rails.soroban_rpc_url,
            treasury,
            Duration::from_secs(5),
        )
        .await
        .ok()?;
        if let Some((vault, deposit)) = found {
            cfg.rails.vault_evm = vault;
            cfg.reference_deposit_evm = format!("0x{}", hex_lower(&deposit));
        }
    }
    Some(cfg)
}

/// Whether the configured vault mints this treasury's burns. A vault is immutably bound to one
/// source treasury, so burning toward another one would strand the funds.
pub async fn vault_serves(cfg: &BackendConfig, treasury: &str) -> bool {
    let Ok(id) = decode_stellar_strkey(treasury, Some(StellarAddressKind::Contract)) else {
        return false;
    };
    let selector = orbitra_rail_cctp::prepare::keccak256(b"sourceTreasury()");
    vault_call(cfg, &selector[..4])
        .await
        .is_some_and(|r| r.eq_ignore_ascii_case(&format!("0x{}", hex_lower(&id))))
}

/// The vault's `claims(digest).lastAttempt`; `execute` accepts only that plus one.
pub async fn vault_last_attempt(cfg: &BackendConfig, digest: &str) -> Option<u32> {
    let mut data = vec![0xef, 0xf0, 0xf5, 0x92]; // claims(bytes32)
    data.extend_from_slice(&crate::treasury::parse_hex32(digest)?);
    parse_last_attempt(&vault_call(cfg, &data).await?)
}

/// Fifth word of (beneficiary, token, net, fundedAt, lastAttempt, state).
fn parse_last_attempt(result: &str) -> Option<u32> {
    u32::from_str_radix(claim_word(result, 4)?, 16).ok()
}

fn claim_word(result: &str, index: usize) -> Option<&str> {
    let words = result.strip_prefix("0x").filter(|r| r.len() == 6 * 64)?;
    words.get(index * 64..(index + 1) * 64)
}

/// Refuses a `retry` or `deposit` of a funded claim whose `claims(digest).net` the deposit contract
/// cannot be shown to accept: every `execute` of an over-cap claim reverts. Never used for reclaim.
pub async fn require_claim_capacity(
    cfg: &BackendConfig,
    handler: [u8; 20],
    digest: &str,
    trace_id: &str,
) -> Result<(), ApiError> {
    let mut data = vec![0xef, 0xf0, 0xf5, 0x92]; // claims(bytes32)
    data.extend_from_slice(
        &crate::treasury::parse_hex32(digest).ok_or_else(|| capacity_unknown(trace_id))?,
    );
    let net = vault_call(cfg, &data)
        .await
        .and_then(|r| u128::from_str_radix(claim_word(&r, 2)?, 16).ok());
    let checked = match net {
        // In 7-decimal source units with no fee the range is exactly `net`.
        Some(net) => {
            require_deposit_capacity(cfg, handler, net.saturating_mul(10), 0, trace_id).await
        }
        None => Err(capacity_unknown(trace_id)),
    };
    checked.map_err(|mut err| {
        if matches!(
            err.body.code,
            ErrorCode::DepositOverCapacity | ErrorCode::DepositCapacityUnknown
        ) {
            err.body.next_step = "Reclaim the funded claim, or check the deposit limit.".to_owned();
        }
        err
    })
}

async fn vault_call(cfg: &BackendConfig, data: &[u8]) -> Option<String> {
    eth_call(cfg, cfg.rails.vault_evm, data).await
}

async fn eth_call(cfg: &BackendConfig, to: [u8; 20], data: &[u8]) -> Option<String> {
    let call = serde_json::json!({
        "to": format!("0x{}", hex_lower(&to)),
        "data": format!("0x{}", hex_lower(data)),
    });
    sepolia_rpc(cfg, "eth_call", serde_json::json!([call, "latest"])).await
}

async fn sepolia_rpc(
    cfg: &BackendConfig,
    method: &str,
    params: serde_json::Value,
) -> Option<String> {
    let body = serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .ok()?;
    let resp = client
        .post(cfg.rails.sepolia_rpc_url.trim())
        .json(&body)
        .send()
        .await
        .ok()?;
    let val: serde_json::Value = resp.json().await.ok()?;
    Some(val.get("result")?.as_str()?.to_owned())
}

/// Refuses a new deposit to a contract: only the beneficiary can retry or reclaim a failed one, and
/// only a signing wallet can be linked. An EIP-7702 delegation is still a wallet. Never used on a
/// funded claim.
// shortcut: an address whose code is deployed after dispatch still passes; only an ownership proof
// by the beneficiary would close that.
pub async fn require_wallet_beneficiary(
    cfg: &BackendConfig,
    beneficiary: [u8; 20],
    trace_id: &str,
) -> Result<(), ApiError> {
    let params = serde_json::json!([format!("0x{}", hex_lower(&beneficiary)), "latest"]);
    let code = sepolia_rpc(cfg, "eth_getCode", params)
        .await
        .and_then(|c| Some(c.strip_prefix("0x")?.to_ascii_lowercase()))
        .filter(|c| c.len() % 2 == 0 && c.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
    if code.is_empty() || (code.len() == 46 && code.starts_with("ef0100")) {
        return Ok(());
    }
    Err(crate::treasury::api_error(
        StatusCode::UNPROCESSABLE_ENTITY,
        ErrorCode::UnsupportedRoute,
        "The beneficiary is a contract, which cannot recover a failed deposit.",
        "Use a personal wallet address as the beneficiary.",
        trace_id.into(),
    ))
}

/// `ReferenceDeposit.capacity()` of `handler` in Sepolia USDC base units. `None` unless the chain
/// also confirms that this contract takes this USDC from this treasury's vault.
async fn deposit_capacity(cfg: &BackendConfig, handler: [u8; 20]) -> Option<u128> {
    let word = async |signature: &str| {
        let hash = orbitra_rail_cctp::prepare::keccak256(signature.as_bytes());
        let out = eth_call(cfg, handler, &hash[..4]).await?;
        let hex = out.strip_prefix("0x")?;
        (hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| hex.to_ascii_lowercase())
    };
    let usdc = orbitra_rail_cctp::message::SEPOLIA_USDC_ERC20
        .trim_start_matches("0x")
        .to_ascii_lowercase();
    if word("token()").await? != format!("{usdc:0>64}")
        || word("vault()").await? != format!("{:0>64}", hex_lower(&cfg.rails.vault_evm))
    {
        return None;
    }
    let (high, low) = {
        let cap = word("capacity()").await?;
        (
            cap[..32].to_owned(),
            u128::from_str_radix(&cap[32..], 16).ok()?,
        )
    };
    Some(if high.bytes().all(|b| b == b'0') {
        low
    } else {
        u128::MAX
    })
}

/// The destination range of an outbound deposit (7-decimal burn, 6-decimal mint, fee at most
/// `fee_cap`) against the contract's per-deposit cap.
pub fn classify_deposit(
    gross: u128,
    fee_cap: u128,
    cap: Option<u128>,
    observed_at: String,
) -> DepositCapacity {
    let net_max = gross / 10;
    let net_min = gross.saturating_sub(fee_cap) / 10;
    let status = match cap {
        Some(cap) if net_min > cap => CapacityStatus::Exceeds,
        Some(cap) if net_max <= cap => CapacityStatus::Fits,
        _ => CapacityStatus::Uncertain,
    };
    DepositCapacity {
        // `u128::MAX` stands for a cap too wide to hold: it fits, and is not shown as a number.
        cap: cap.filter(|c| *c != u128::MAX).map(|c| c.to_string()),
        net_min: net_min.to_string(),
        net_max: net_max.to_string(),
        status,
        observed_at,
    }
}

/// The capacity block of a deposit quote, read fresh from the chain.
pub async fn quote_capacity(
    cfg: &BackendConfig,
    treasury: &str,
    gross: u128,
    fee_cap: u128,
    observed_at: String,
) -> DepositCapacity {
    let cap = match config_for_treasury(cfg, treasury).await {
        Some(cfg) => match parse_evm_bytes(&cfg.reference_deposit_evm) {
            Some(handler) => deposit_capacity(&cfg, handler).await,
            None => None,
        },
        None => None,
    };
    classify_deposit(gross, fee_cap, cap, observed_at)
}

/// Refuses a deposit that the destination contract cannot be shown to accept. `cfg` is the
/// treasury's own, `handler` the deposit contract the intent binds.
pub async fn require_deposit_capacity(
    cfg: &BackendConfig,
    handler: [u8; 20],
    gross: u128,
    fee_cap: u128,
    trace_id: &str,
) -> Result<(), ApiError> {
    // The treasury's deposit contract changed after the intent was bound to it.
    if parse_evm_bytes(&cfg.reference_deposit_evm) != Some(handler) {
        return Err(crate::treasury::state_conflict(trace_id));
    }
    let cap = deposit_capacity(cfg, handler).await;
    match classify_deposit(gross, fee_cap, cap, String::new()).status {
        CapacityStatus::Fits => Ok(()),
        CapacityStatus::Exceeds => Err(crate::treasury::api_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::DepositOverCapacity,
            "The destination deposit cannot accept this amount.",
            "Quote a smaller amount. Void or cancel this intent to release its hold.",
            trace_id.into(),
        )),
        CapacityStatus::Uncertain => Err(capacity_unknown(trace_id)),
    }
}

pub fn capacity_unknown(trace_id: &str) -> ApiError {
    let mut err = crate::treasury::api_error(
        StatusCode::SERVICE_UNAVAILABLE,
        ErrorCode::DepositCapacityUnknown,
        "The destination deposit capacity could not be confirmed.",
        "Request a new quote and review it.",
        trace_id.into(),
    );
    err.body.retryable = true;
    err
}

fn build_cctp_client(cfg: &BackendConfig) -> Result<LiveCircleRail, String> {
    let ref_dep = parse_evm_address_hex(&cfg.reference_deposit_evm)
        .map_err(|_| "cctp reference deposit address is not configured".to_owned())?;
    LiveCircleRail::new(CctpRpcConfig {
        iris_base_url: cfg.rails.iris_base_url.clone(),
        soroban_rpc_url: cfg.rails.soroban_rpc_url.clone(),
        sepolia_rpc_url: cfg.rails.sepolia_rpc_url.clone(),
        timeout: Duration::from_secs(5),
        retry_delays: vec![Duration::from_millis(200)],
        vault_address: cfg.rails.vault_evm,
        reference_deposit_address: ref_dep,
        message_transmitter_address: [0u8; 20],
        relayer_address: [0u8; 20],
        treasury_b32: [0u8; 32],
        epoch: [0u8; 32],
        org_id: String::new(),
    })
}

fn build_oft_client(cfg: &BackendConfig, org_id: &str) -> Result<LiveOftRail, String> {
    LiveOftRail::new(LayerZeroRpcConfig {
        lz_scan_base_url: cfg.rails.lz_scan_base_url.clone(),
        soroban_rpc_url: cfg.rails.soroban_rpc_url.clone(),
        sepolia_rpc_url: cfg.rails.sepolia_rpc_url.clone(),
        sepolia_oft: if cfg.rails.lz_sepolia_oft == [0u8; 20] {
            String::new()
        } else {
            lz_hex_prefixed(&cfg.rails.lz_sepolia_oft)
        },
        timeout: Duration::from_secs(5),
        retry_delays: vec![Duration::from_millis(200)],
        oft_contract: cfg.rails.lz_oft_contract.clone(),
        stellar_endpoint: cfg.rails.lz_stellar_endpoint.clone(),
        dst_eid: orbitra_rail_layerzero::packet::SEPOLIA_EID,
        org_id: org_id.to_owned(),
        policy_native_cap: 5_000_000,
    })
}

fn build_its_client(cfg: &BackendConfig, org_id: &str) -> Result<LiveItsRail, String> {
    LiveItsRail::new(AxelarRpcConfig {
        axelarscan_base_url: cfg.rails.axelarscan_base_url.clone(),
        soroban_rpc_url: cfg.rails.soroban_rpc_url.clone(),
        sepolia_rpc_url: cfg.rails.sepolia_rpc_url.clone(),
        timeout: Duration::from_secs(5),
        retry_delays: vec![Duration::from_millis(200)],
        its_gateway: cfg.rails.axelar_its_gateway.clone(),
        registration: cfg.rails.axelar_registration.clone(),
        epoch: cfg.rails.axelar_epoch,
        token_id: cfg.rails.axelar_token_id,
        org_id: org_id.to_owned(),
        policy_native_cap: 5_000_000,
    })
}

pub async fn resolve_route_capabilities(
    cfg: &BackendConfig,
    checked_at: &str,
) -> Vec<RouteCapability> {
    if cfg.rails.mode == "TESTNET"
        && cfg.rails.live_probe_routes
        && !cfg.rails.routes_enabled.is_empty()
    {
        let mut out = Vec::with_capacity(4);
        let probe_cctp = cfg
            .rails
            .routes_enabled
            .contains("cctp-stellar-sepolia-usdc-v1")
            || cfg
                .rails
                .routes_enabled
                .contains("cctp-sepolia-stellar-usdc-v1");
        let probe_oft = cfg
            .rails
            .routes_enabled
            .contains("oft-stellar-sepolia-orblz-v1");
        let probe_its = cfg
            .rails
            .routes_enabled
            .contains("its-stellar-sepolia-orbax-v1");
        let cctp_caps = if probe_cctp {
            match build_cctp_client(cfg) {
                Ok(rail) => rail.capabilities().await.unwrap_or_default(),
                Err(_) => Vec::new(),
            }
        } else {
            Vec::new()
        };
        let oft_caps = if probe_oft {
            match build_oft_client(cfg, "") {
                Ok(rail) => rail.capabilities().await.unwrap_or_default(),
                Err(_) => Vec::new(),
            }
        } else {
            Vec::new()
        };
        let its_caps = if probe_its {
            match build_its_client(cfg, "") {
                Ok(rail) => rail.capabilities().await.unwrap_or_default(),
                Err(_) => Vec::new(),
            }
        } else {
            Vec::new()
        };
        let mut by_route: std::collections::BTreeMap<String, RouteCapability> =
            std::collections::BTreeMap::new();
        for cap in cctp_caps.into_iter().chain(oft_caps).chain(its_caps) {
            by_route.insert(route_id_str(&cap.route).to_owned(), cap);
        }
        for mut cap in static_route_capabilities(cfg, checked_at) {
            let key = route_id_str(&cap.route);
            if cfg.rails.routes_enabled.contains(key) {
                if let Some(mut live) = by_route.remove(key) {
                    if cfg.rails.live_verified_routes.contains(key) && live.available {
                        live.evidence = EvidenceLevel::LiveVerified;
                    }
                    out.push(live);
                    continue;
                }
                cap.available = false;
                cap.reason = "Live route probe failed".to_owned();
            }
            out.push(cap);
        }
        return out;
    }

    static_route_capabilities(cfg, checked_at)
}

pub fn static_route_capabilities(cfg: &BackendConfig, checked_at: &str) -> Vec<RouteCapability> {
    let entry = |route: RouteId,
                 source: NetworkId,
                 destination: NetworkId,
                 asset: &str,
                 destination_asset: &str,
                 actions: Vec<Action>,
                 default_evidence: EvidenceLevel| {
        let rid = route_id_str(&route);
        let enabled = cfg.rails.mode == "TESTNET" && cfg.rails.routes_enabled.contains(rid);
        let evidence = if enabled && cfg.rails.live_verified_routes.contains(rid) {
            EvidenceLevel::LiveVerified
        } else {
            default_evidence
        };
        let reason = if enabled {
            "Enabled by signed TESTNET manifest".to_owned()
        } else {
            "Awaiting testnet evidence".to_owned()
        };
        RouteCapability {
            route,
            source,
            destination,
            asset: asset.to_owned(),
            destination_asset: destination_asset.to_owned(),
            actions,
            evidence,
            available: enabled,
            reason,
            checked_at: checked_at.to_owned(),
        }
    };

    vec![
        entry(
            RouteId::CctpStellarSepoliaUsdcV1,
            NetworkId::StellarTestnet,
            NetworkId::Eip15511155111,
            STELLAR_USDC_ASSET_ID,
            SEPOLIA_USDC_ASSET_ID,
            vec![Action::ReferenceDeposit],
            EvidenceLevel::DocVerified,
        ),
        entry(
            RouteId::CctpSepoliaStellarUsdcV1,
            NetworkId::Eip15511155111,
            NetworkId::StellarTestnet,
            SEPOLIA_USDC_ASSET_ID,
            STELLAR_USDC_ASSET_ID,
            vec![Action::Transfer],
            EvidenceLevel::DocVerified,
        ),
        entry(
            RouteId::OftStellarSepoliaOrblzV1,
            NetworkId::StellarTestnet,
            NetworkId::Eip15511155111,
            ORBLZ_SOURCE_ASSET_ID,
            ORBLZ_DEST_ASSET_ID,
            vec![Action::Transfer],
            EvidenceLevel::Unverified,
        ),
        entry(
            RouteId::ItsStellarSepoliaOrbaxV1,
            NetworkId::StellarTestnet,
            NetworkId::Eip15511155111,
            ORBAX_ASSET_ID,
            ORBAX_ASSET_ID,
            vec![Action::Transfer],
            EvidenceLevel::Unverified,
        ),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiveQuoteFees {
    pub token_fee: u128,
    pub native_cap: u128,
}

pub async fn fetch_live_quote_fees(
    cfg: &BackendConfig,
    req: &QuoteRequest,
    org_id: &str,
) -> Result<Option<LiveQuoteFees>, String> {
    if !is_route_live_enabled(cfg, &req.route) {
        return Ok(None);
    }
    match req.route {
        RouteId::CctpStellarSepoliaUsdcV1 => {
            let client = build_cctp_client(cfg)?;
            let fee_msg = client
                .fetch_iris_fee_units(STELLAR_TESTNET_DOMAIN, SEPOLIA_DOMAIN)
                .await?;
            let token_fee = u128::from(fee_msg)
                .checked_mul(10)
                .ok_or_else(|| "cctp fee overflow".to_owned())?;
            Ok(Some(LiveQuoteFees {
                token_fee,
                native_cap: 5_000_000,
            }))
        }
        RouteId::CctpSepoliaStellarUsdcV1 => {
            let client = build_cctp_client(cfg)?;
            let fee_msg = client
                .fetch_iris_fee_units(SEPOLIA_DOMAIN, STELLAR_TESTNET_DOMAIN)
                .await?;
            Ok(Some(LiveQuoteFees {
                token_fee: u128::from(fee_msg),
                native_cap: 100_000_000_000_000,
            }))
        }
        RouteId::OftStellarSepoliaOrblzV1 => {
            let client = build_oft_client(cfg, org_id)?;
            let q = client.quote(req.clone()).await.map_err(|e| e.to_string())?;
            let token_fee = q
                .fee
                .parse::<u128>()
                .map_err(|_| "invalid oft fee".to_owned())?;
            let native_cap = q
                .native_cap
                .parse::<u128>()
                .map_err(|_| "invalid oft native_cap".to_owned())?;
            Ok(Some(LiveQuoteFees {
                token_fee,
                native_cap,
            }))
        }
        RouteId::ItsStellarSepoliaOrbaxV1 => {
            let client = build_its_client(cfg, org_id)?;
            let q = client.quote(req.clone()).await.map_err(|e| e.to_string())?;
            let token_fee = q
                .fee
                .parse::<u128>()
                .map_err(|_| "invalid its fee".to_owned())?;
            let native_cap = q
                .native_cap
                .parse::<u128>()
                .map_err(|_| "invalid its native_cap".to_owned())?;
            Ok(Some(LiveQuoteFees {
                token_fee,
                native_cap,
            }))
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DecodedBinaryEvmCall {
    pub chain_id: u64,
    pub to: String,
    pub calldata: Vec<u8>,
}

pub fn decode_binary_evm_call(unsigned_b64: &str) -> Option<DecodedBinaryEvmCall> {
    let raw = base64_decode(unsigned_b64)?;
    const MAGIC: &[u8] = b"EVM/CALL/1\0";
    if !raw.starts_with(MAGIC) || raw.len() < MAGIC.len() + 8 + 20 + 4 {
        return None;
    }
    let mut off = MAGIC.len();
    let chain_id = u64::from_be_bytes(raw[off..off + 8].try_into().ok()?);
    off += 8;
    let to = format!("0x{}", hex_lower(&raw[off..off + 20]));
    off += 20;
    let len = u32::from_be_bytes(raw[off..off + 4].try_into().ok()?) as usize;
    off += 4;
    if raw.len() != off.checked_add(len)? {
        return None;
    }
    Some(DecodedBinaryEvmCall {
        chain_id,
        to,
        calldata: raw[off..].to_vec(),
    })
}

#[allow(clippy::too_many_arguments)]
pub fn encode_evm_json_envelope(
    network: &str,
    signer: &str,
    contract_target: &str,
    method: &str,
    chain_id_hex: &str,
    calldata: &[u8],
    digest: &str,
    recipient: Option<&str>,
    gross: Option<&str>,
    minimum: Option<&str>,
    fee_cap: Option<&str>,
    nonce: Option<&str>,
    deadline: Option<&str>,
) -> String {
    let to = contract_target.to_ascii_lowercase();
    let mut obj = serde_json::Map::new();
    obj.insert(
        "network".to_owned(),
        serde_json::Value::String(network.to_owned()),
    );
    obj.insert(
        "signer".to_owned(),
        serde_json::Value::String(signer.to_owned()),
    );
    obj.insert(
        "contractTarget".to_owned(),
        serde_json::Value::String(to.clone()),
    );
    obj.insert(
        "method".to_owned(),
        serde_json::Value::String(method.to_owned()),
    );
    obj.insert("to".to_owned(), serde_json::Value::String(to));
    obj.insert(
        "data".to_owned(),
        serde_json::Value::String(format!("0x{}", hex_lower(calldata))),
    );
    obj.insert(
        "value".to_owned(),
        serde_json::Value::String("0x0".to_owned()),
    );
    obj.insert(
        "chainId".to_owned(),
        serde_json::Value::String(chain_id_hex.to_owned()),
    );
    obj.insert(
        "digest".to_owned(),
        serde_json::Value::String(digest.to_owned()),
    );
    if let Some(v) = recipient {
        obj.insert(
            "recipient".to_owned(),
            serde_json::Value::String(v.to_owned()),
        );
    }
    if let Some(v) = gross {
        obj.insert("gross".to_owned(), serde_json::Value::String(v.to_owned()));
    }
    if let Some(v) = minimum {
        obj.insert(
            "minimum".to_owned(),
            serde_json::Value::String(v.to_owned()),
        );
    }
    if let Some(v) = fee_cap {
        obj.insert("feeCap".to_owned(), serde_json::Value::String(v.to_owned()));
    }
    if let Some(v) = nonce {
        obj.insert("nonce".to_owned(), serde_json::Value::String(v.to_owned()));
    }
    if let Some(v) = deadline {
        obj.insert(
            "deadline".to_owned(),
            serde_json::Value::String(v.to_owned()),
        );
    }
    let json_bytes = serde_json::Value::Object(obj).to_string();
    base64_encode(json_bytes.as_bytes())
}

fn push_xdr_opaque(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
    out.extend_from_slice(bytes);
    let rem = bytes.len() % 4;
    if rem != 0 {
        out.extend_from_slice(&vec![0u8; 4 - rem]);
    }
}

fn push_sc_address(out: &mut Vec<u8>, addr: &str) -> Option<()> {
    out.extend_from_slice(&18u32.to_be_bytes()); // SCV_ADDRESS
    if addr.starts_with('G') {
        let pk = decode_stellar_strkey(addr, Some(StellarAddressKind::Account)).ok()?;
        out.extend_from_slice(&0u32.to_be_bytes()); // SC_ADDRESS_TYPE_ACCOUNT
        out.extend_from_slice(&0u32.to_be_bytes()); // PUBLIC_KEY_TYPE_ED25519
        out.extend_from_slice(&pk);
        Some(())
    } else if addr.starts_with('C') {
        let cid = decode_stellar_strkey(addr, Some(StellarAddressKind::Contract)).ok()?;
        out.extend_from_slice(&1u32.to_be_bytes()); // SC_ADDRESS_TYPE_CONTRACT
        out.extend_from_slice(&cid);
        Some(())
    } else {
        None
    }
}

fn push_sc_symbol(out: &mut Vec<u8>, sym: &str) {
    out.extend_from_slice(&15u32.to_be_bytes()); // SCV_SYMBOL
    push_xdr_opaque(out, sym.as_bytes());
}

fn push_sc_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend_from_slice(&13u32.to_be_bytes()); // SCV_BYTES
    push_xdr_opaque(out, bytes);
}

fn push_sc_bool(out: &mut Vec<u8>, v: bool) {
    out.extend_from_slice(&0u32.to_be_bytes()); // SCV_BOOL
    out.extend_from_slice(&(u32::from(v)).to_be_bytes());
}

fn push_sc_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&3u32.to_be_bytes()); // SCV_U32
    out.extend_from_slice(&v.to_be_bytes());
}

fn push_sc_u64(out: &mut Vec<u8>, v: u64) {
    out.extend_from_slice(&5u32.to_be_bytes()); // SCV_U64
    out.extend_from_slice(&v.to_be_bytes());
}

fn push_sc_i128(out: &mut Vec<u8>, v: i128) {
    out.extend_from_slice(&10u32.to_be_bytes()); // SCV_I128
    out.extend_from_slice(&((v >> 64) as i64).to_be_bytes());
    out.extend_from_slice(&(v as u64).to_be_bytes());
}

pub fn encode_sc_bool(v: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(8);
    push_sc_bool(&mut out, v);
    out
}

pub fn encode_sc_u32(v: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(8);
    push_sc_u32(&mut out, v);
    out
}

pub fn encode_sc_u64(v: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(12);
    push_sc_u64(&mut out, v);
    out
}

pub fn encode_sc_bytes(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + bytes.len());
    push_sc_bytes(&mut out, bytes);
    out
}

pub fn encode_sc_address(addr: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(44);
    push_sc_address(&mut out, addr)?;
    Some(out)
}

fn push_sc_vec(out: &mut Vec<u8>, items: &[Vec<u8>]) {
    out.extend_from_slice(&16u32.to_be_bytes()); // SCV_VEC
    out.extend_from_slice(&1u32.to_be_bytes()); // SCVec *vec present
    out.extend_from_slice(&(items.len() as u32).to_be_bytes());
    for item in items {
        out.extend_from_slice(item);
    }
}

pub fn encode_sc_grant(
    id: &[u8; 32],
    agent: &str,
    route: u32,
    asset: &[u8],
    cap: i128,
    until: u64,
) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(256);
    out.extend_from_slice(&17u32.to_be_bytes()); // SCV_MAP
    out.extend_from_slice(&1u32.to_be_bytes()); // SCMap *map present
    out.extend_from_slice(&6u32.to_be_bytes()); // 6 sorted fields
    push_sc_symbol(&mut out, "agent");
    push_sc_address(&mut out, agent)?;
    push_sc_symbol(&mut out, "asset");
    push_sc_bytes(&mut out, asset);
    push_sc_symbol(&mut out, "cap");
    push_sc_i128(&mut out, cap);
    push_sc_symbol(&mut out, "id");
    push_sc_bytes(&mut out, id);
    push_sc_symbol(&mut out, "route");
    push_sc_u32(&mut out, route);
    push_sc_symbol(&mut out, "until");
    push_sc_u64(&mut out, until);
    Some(out)
}

#[allow(clippy::too_many_arguments)]
pub fn encode_sc_rules(
    start: u64,
    end: u64,
    asset: &[u8],
    routes: &[u32],
    beneficiaries: &[Vec<u8>],
    actions: &[u32],
    per_intent: i128,
    daily: i128,
    exposure: i128,
    fee_cap: i128,
    native_cap: i128,
    minimum: i128,
    threshold: u32,
    approvers: &[String],
) -> Option<Vec<u8>> {
    let action_sc: Vec<Vec<u8>> = actions.iter().map(|&v| encode_sc_u32(v)).collect();
    let mut approver_sc = Vec::with_capacity(approvers.len());
    for a in approvers {
        approver_sc.push(encode_sc_address(a)?);
    }
    let ben_sc: Vec<Vec<u8>> = beneficiaries.iter().map(|b| encode_sc_bytes(b)).collect();
    let route_sc: Vec<Vec<u8>> = routes.iter().map(|&v| encode_sc_u32(v)).collect();

    let mut out = Vec::with_capacity(512);
    out.extend_from_slice(&17u32.to_be_bytes()); // SCV_MAP
    out.extend_from_slice(&1u32.to_be_bytes()); // SCMap *map present
    out.extend_from_slice(&14u32.to_be_bytes()); // 14 exact alphabetically sorted fields

    push_sc_symbol(&mut out, "actions");
    push_sc_vec(&mut out, &action_sc);
    push_sc_symbol(&mut out, "approvers");
    push_sc_vec(&mut out, &approver_sc);
    push_sc_symbol(&mut out, "asset");
    push_sc_bytes(&mut out, asset);
    push_sc_symbol(&mut out, "beneficiaries");
    push_sc_vec(&mut out, &ben_sc);
    push_sc_symbol(&mut out, "daily");
    push_sc_i128(&mut out, daily);
    push_sc_symbol(&mut out, "end");
    push_sc_u64(&mut out, end);
    push_sc_symbol(&mut out, "exposure");
    push_sc_i128(&mut out, exposure);
    push_sc_symbol(&mut out, "fee_cap");
    push_sc_i128(&mut out, fee_cap);
    push_sc_symbol(&mut out, "minimum");
    push_sc_i128(&mut out, minimum);
    push_sc_symbol(&mut out, "native_cap");
    push_sc_i128(&mut out, native_cap);
    push_sc_symbol(&mut out, "per_intent");
    push_sc_i128(&mut out, per_intent);
    push_sc_symbol(&mut out, "routes");
    push_sc_vec(&mut out, &route_sc);
    push_sc_symbol(&mut out, "start");
    push_sc_u64(&mut out, start);
    push_sc_symbol(&mut out, "threshold");
    push_sc_u32(&mut out, threshold);
    Some(out)
}

pub fn encode_bound_intent_scval(bound: &orbitra_rail_common::BoundIntent) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(1024);
    out.extend_from_slice(&17u32.to_be_bytes()); // SCV_MAP
    out.extend_from_slice(&1u32.to_be_bytes()); // SCMap *map present
    out.extend_from_slice(&22u32.to_be_bytes()); // 22 sorted fields

    push_sc_symbol(&mut out, "action");
    push_sc_u32(&mut out, bound.action);

    push_sc_symbol(&mut out, "beneficiary");
    push_sc_bytes(&mut out, &bound.beneficiary);

    push_sc_symbol(&mut out, "chain_id");
    push_sc_u64(&mut out, bound.chain_id);

    push_sc_symbol(&mut out, "deadline");
    push_sc_u64(&mut out, bound.deadline);

    push_sc_symbol(&mut out, "destination_asset");
    push_sc_bytes(&mut out, bound.destination_asset.as_bytes());

    push_sc_symbol(&mut out, "epoch");
    push_sc_bytes(&mut out, &bound.epoch);

    push_sc_symbol(&mut out, "fee_cap");
    push_sc_i128(&mut out, bound.fee_cap);

    push_sc_symbol(&mut out, "grant_id");
    push_sc_bytes(&mut out, &bound.grant_id);

    push_sc_symbol(&mut out, "gross");
    push_sc_i128(&mut out, bound.gross);

    push_sc_symbol(&mut out, "handler");
    push_sc_bytes(&mut out, &bound.handler);

    push_sc_symbol(&mut out, "minimum");
    push_sc_i128(&mut out, bound.minimum);

    push_sc_symbol(&mut out, "native_cap");
    push_sc_i128(&mut out, bound.native_cap);

    push_sc_symbol(&mut out, "network_hash");
    push_sc_bytes(&mut out, &bound.network_hash);

    push_sc_symbol(&mut out, "nonce");
    push_sc_bytes(&mut out, &bound.nonce);

    push_sc_symbol(&mut out, "org");
    push_sc_bytes(&mut out, &bound.org);

    push_sc_symbol(&mut out, "policy_hash");
    push_sc_bytes(&mut out, &bound.policy_hash);

    push_sc_symbol(&mut out, "proposer");
    push_sc_address(&mut out, &bound.proposer)?;

    push_sc_symbol(&mut out, "quote_hash");
    push_sc_bytes(&mut out, &bound.quote_hash);

    push_sc_symbol(&mut out, "route");
    push_sc_u32(&mut out, bound.route);

    push_sc_symbol(&mut out, "source_asset");
    push_sc_bytes(&mut out, bound.source_asset.as_bytes());

    push_sc_symbol(&mut out, "treasury");
    push_sc_address(&mut out, &bound.treasury)?;

    push_sc_symbol(&mut out, "version");
    push_sc_u32(&mut out, bound.version);

    Some(out)
}

const STELLAR_XLM_SAC: &str = "CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC";

/// The RPC proposes what the signer's wallet will authorize, so nothing it returns is trusted:
/// at most one source-account entry, over exactly the call tree the server expects. Address
/// credentials are never taken from the RPC; the server builds those itself. `None` rejects.
fn checked_auth(
    returned: Option<&serde_json::Value>,
    expected: impl Fn(&SorobanAuthorizedInvocation) -> bool,
) -> Option<Vec<SorobanAuthorizationEntry>> {
    let Some(returned) = returned else {
        return Some(Vec::new());
    };
    let items = returned.as_array()?;
    if items.len() > 1 {
        return None;
    }
    items
        .iter()
        .map(|item| {
            let entry =
                SorobanAuthorizationEntry::from_xdr_base64(item.as_str()?, Limits::len(128 * 1024))
                    .ok()?;
            (entry.credentials == SorobanCredentials::SourceAccount
                && expected(&entry.root_invocation))
            .then_some(entry)
        })
        .collect()
}

fn contract_call(
    contract: ScAddress,
    function: &str,
    args: Vec<ScVal>,
    sub_invocations: Vec<SorobanAuthorizedInvocation>,
) -> Option<SorobanAuthorizedInvocation> {
    Some(SorobanAuthorizedInvocation {
        function: SorobanAuthorizedFunction::ContractFn(InvokeContractArgs {
            contract_address: contract,
            function_name: ScSymbol(function.try_into().ok()?),
            args: args.try_into().ok()?,
        }),
        sub_invocations: sub_invocations.try_into().ok()?,
    })
}

/// The OFT and ITS rails also take the native fee from the operator, so `dispatch` on those
/// routes carries `rail.send_*` and one XLM transfer below the root.
struct OperatorFee {
    rail: ScAddress,
    function: &'static str,
    rail_args: Vec<ScVal>,
    operator: ScAddress,
    to: ScAddress,
    cap: i128,
    /// ITS pays the whole cap; OFT pays the endpoint's quote, at most the cap.
    exact: bool,
}

impl OperatorFee {
    fn matches(&self, subs: &[SorobanAuthorizedInvocation]) -> bool {
        // The quoted amount is the only value read from the RPC's tree.
        let Some(amount) = subs
            .first()
            .and_then(|rail| rail.sub_invocations.first())
            .and_then(|transfer| match &transfer.function {
                SorobanAuthorizedFunction::ContractFn(c) => match c.args.last()? {
                    ScVal::I128(v) => Some((i128::from(v.hi) << 64) | i128::from(v.lo)),
                    _ => None,
                },
                _ => None,
            })
        else {
            return false;
        };
        if amount <= 0 || amount > self.cap || (self.exact && amount != self.cap) {
            return false;
        }
        let tree = || {
            let transfer = contract_call(
                strkey_to_sc_address(STELLAR_XLM_SAC)?,
                "transfer",
                vec![
                    ScVal::Address(self.operator.clone()),
                    ScVal::Address(self.to.clone()),
                    ScVal::I128(Int128Parts {
                        hi: (amount >> 64) as i64,
                        lo: amount as u64,
                    }),
                ],
                Vec::new(),
            )?;
            contract_call(
                self.rail.clone(),
                self.function,
                self.rail_args.clone(),
                vec![transfer],
            )
        };
        tree().is_some_and(|rail| subs == [rail])
    }
}

/// `None` for routes whose rail takes nothing from the operator, and when the rail is unknown;
/// either way no sub-invocation is then accepted.
fn dispatch_operator_fee(
    signer: &str,
    treasury: &str,
    bound: &orbitra_rail_common::BoundIntent,
    rails: &[String],
    oft_endpoint: &str,
) -> Option<OperatorFee> {
    // Mirrors `resolve_rail` in the treasury policy contract.
    let index = match (bound.route, rails.len()) {
        (3, 2 | 3) => 1,
        (3, 4) => 2,
        (4, 3) => 2,
        (4, 4) => 3,
        _ => return None,
    };
    let oft = bound.route == 3;
    let rail = strkey_to_sc_address(rails.get(index)?)?;
    let operator = strkey_to_sc_address(signer)?;
    let intent =
        ScVal::from_xdr(encode_bound_intent_scval(bound)?, Limits::len(128 * 1024)).ok()?;
    Some(OperatorFee {
        to: if oft {
            strkey_to_sc_address(oft_endpoint)?
        } else {
            rail.clone()
        },
        function: if oft { "send_oft" } else { "send_its" },
        rail_args: vec![
            ScVal::Address(strkey_to_sc_address(treasury)?),
            intent,
            ScVal::Address(operator.clone()),
        ],
        operator,
        rail,
        cap: bound.native_cap,
        exact: !oft,
    })
}

/// 5 XLM: far above a real testnet invoke or deploy, far below the u32 maximum.
const DEFAULT_MAX_TX_FEE_STROOPS: u32 = 50_000_000;

/// A set but unreadable ceiling refuses every transaction rather than fall back to the default.
fn parse_fee_ceiling(raw: Option<&str>) -> u32 {
    match raw.map(str::trim) {
        None | Some("") => DEFAULT_MAX_TX_FEE_STROOPS,
        Some(v) => v.parse().unwrap_or(0),
    }
}

/// The transaction fee to sign for a simulated `min_fee`, or None above the operator ceiling.
/// The RPC is untrusted here: the signed fee is all the network may charge the signer.
fn capped_tx_fee(min_fee: u64) -> Option<u32> {
    let ceiling = parse_fee_ceiling(
        std::env::var_os("ORBITRA_MAX_SOROBAN_FEE_STROOPS")
            .as_ref()
            .map(|v| v.to_str().unwrap_or("invalid")),
    );
    let fee = u32::try_from(min_fee.saturating_add(100))
        .ok()
        .filter(|fee| *fee <= ceiling);
    if fee.is_none() {
        eprintln!(
            "orbitra-api refused simulated fee: min_resource_fee={min_fee} ceiling={ceiling}"
        );
    }
    fee
}

#[allow(clippy::too_many_arguments)]
fn build_soroban_invoke_tx_xdr(
    signer_pk: &[u8; 32],
    fee: u32,
    seq_num: i64,
    contract_id: &[u8; 32],
    fn_name: &str,
    args: &[Vec<u8>],
    auth_entries: &[Vec<u8>],
    soroban_data: Option<&[u8]>,
) -> Vec<u8> {
    let args_bytes: usize = args.iter().map(Vec::len).sum();
    let mut out = Vec::with_capacity(512 + args_bytes);
    out.extend_from_slice(&2u32.to_be_bytes()); // ENVELOPE_TYPE_TX
    out.extend_from_slice(&0u32.to_be_bytes()); // KEY_TYPE_ED25519
    out.extend_from_slice(signer_pk);
    out.extend_from_slice(&fee.to_be_bytes());
    out.extend_from_slice(&seq_num.to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes()); // PRECOND_NONE
    out.extend_from_slice(&0u32.to_be_bytes()); // MEMO_NONE
    out.extend_from_slice(&1u32.to_be_bytes()); // operations len = 1
    out.extend_from_slice(&0u32.to_be_bytes()); // op sourceAccount = None
    out.extend_from_slice(&24u32.to_be_bytes()); // INVOKE_HOST_FUNCTION
    out.extend_from_slice(&0u32.to_be_bytes()); // HOST_FUNCTION_TYPE_INVOKE_CONTRACT
    out.extend_from_slice(&1u32.to_be_bytes()); // SC_ADDRESS_TYPE_CONTRACT
    out.extend_from_slice(contract_id);
    push_xdr_opaque(&mut out, fn_name.as_bytes());
    out.extend_from_slice(&(args.len() as u32).to_be_bytes());
    for arg in args {
        out.extend_from_slice(arg);
    }
    out.extend_from_slice(&(auth_entries.len() as u32).to_be_bytes());
    for entry in auth_entries {
        out.extend_from_slice(entry);
    }
    if let Some(ext_bytes) = soroban_data {
        out.extend_from_slice(&1u32.to_be_bytes());
        out.extend_from_slice(ext_bytes);
    } else {
        out.extend_from_slice(&0u32.to_be_bytes());
    }
    out.extend_from_slice(&0u32.to_be_bytes()); // signatures len = 0
    out
}

pub async fn try_prepare_soroban_invoke_xdr(
    soroban_rpc_url: &str,
    signer: &str,
    contract: &str,
    fn_name: &str,
    args: &[Vec<u8>],
) -> Option<String> {
    try_prepare_soroban_invoke_with_auth(soroban_rpc_url, signer, contract, fn_name, args, &[])
        .await
}

/// With `auth`, the simulation enforces those entries and the envelope carries exactly them.
pub async fn try_prepare_soroban_invoke_with_auth(
    soroban_rpc_url: &str,
    signer: &str,
    treasury_contract: &str,
    fn_name: &str,
    args: &[Vec<u8>],
    auth: &[Vec<u8>],
) -> Option<String> {
    prepare_invoke(
        soroban_rpc_url,
        signer,
        treasury_contract,
        fn_name,
        args,
        auth,
        None,
        &mut String::new(),
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn prepare_invoke(
    soroban_rpc_url: &str,
    signer: &str,
    treasury_contract: &str,
    fn_name: &str,
    args: &[Vec<u8>],
    auth: &[Vec<u8>],
    fee: Option<OperatorFee>,
    sim_error: &mut String,
) -> Option<String> {
    crate::auth::note_simulation_error(None);
    let url = soroban_rpc_url.trim();
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return None;
    }
    if fn_name.trim().is_empty() || fn_name.len() > 64 {
        return None;
    }
    let signer_pk = decode_stellar_strkey(signer, Some(StellarAddressKind::Account)).ok()?;
    let contract_id =
        decode_stellar_strkey(treasury_contract, Some(StellarAddressKind::Contract)).ok()?;

    let mut account_key = Vec::with_capacity(40);
    account_key.extend_from_slice(&0u32.to_be_bytes()); // LEDGER_ENTRY_ACCOUNT
    account_key.extend_from_slice(&0u32.to_be_bytes()); // PUBLIC_KEY_TYPE_ED25519
    account_key.extend_from_slice(&signer_pk);

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .ok()?;

    let ledger_req = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "getLedgerEntries",
        "params": {
            "keys": [base64_encode(&account_key)]
        }
    });
    let ledger_resp: serde_json::Value = client
        .post(url)
        .json(&ledger_req)
        .send()
        .await
        .ok()?
        .json()
        .await
        .ok()?;
    let entry_xdr_b64 = ledger_resp
        .get("result")?
        .get("entries")?
        .as_array()?
        .first()?
        .get("xdr")?
        .as_str()?;
    let entry_raw = base64_decode(entry_xdr_b64)?;
    if entry_raw.len() < 56 || entry_raw[0..4] != 0u32.to_be_bytes() {
        return None;
    }
    let seq_num = i64::from_be_bytes(entry_raw[48..56].try_into().ok()?);
    let next_seq = seq_num.checked_add(1)?;

    let sim_tx = build_soroban_invoke_tx_xdr(
        &signer_pk,
        100,
        next_seq,
        &contract_id,
        fn_name,
        args,
        auth,
        None,
    );
    let sim_req = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "simulateTransaction",
        "params": {
            "transaction": base64_encode(&sim_tx)
        }
    });
    let sim_resp: serde_json::Value = client
        .post(url)
        .json(&sim_req)
        .send()
        .await
        .ok()?
        .json()
        .await
        .ok()?;
    let res = sim_resp.get("result")?;
    if let Some(err) = res.get("error").filter(|v| !v.is_null()) {
        let text: String = err.to_string().chars().take(600).collect();
        eprintln!("simulate {fn_name} on {treasury_contract} failed: {text}");
        crate::auth::note_simulation_error(Some(&text));
        *sim_error = text;
        return None;
    }
    let tx_data_raw = base64_decode(res.get("transactionData")?.as_str()?)?;
    let min_fee = match res.get("minResourceFee")? {
        serde_json::Value::String(s) => s.parse::<u64>().ok()?,
        serde_json::Value::Number(n) => n.as_u64()?,
        _ => return None,
    };
    let auth_entries = if auth.is_empty() {
        let limits = Limits::len(128 * 1024);
        let call_args = args
            .iter()
            .map(|a| ScVal::from_xdr(a, limits.clone()).ok())
            .collect::<Option<Vec<_>>>()?;
        let root = contract_call(
            strkey_to_sc_address(treasury_contract)?,
            fn_name,
            call_args,
            Vec::new(),
        )?;
        let returned = res.get("results").and_then(|r| r.get(0)?.get("auth"));
        checked_auth(returned, |got| {
            got.function == root.function
                && match &fee {
                    Some(fee) => fee.matches(got.sub_invocations.as_slice()),
                    None => got.sub_invocations.is_empty(),
                }
        })?
        .iter()
        .map(|e| e.to_xdr(limits.clone()).ok())
        .collect::<Option<Vec<_>>>()?
    } else {
        auth.to_vec()
    };
    let total_fee = capped_tx_fee(min_fee)?;
    let final_tx = build_soroban_invoke_tx_xdr(
        &signer_pk,
        total_fee,
        next_seq,
        &contract_id,
        fn_name,
        args,
        &auth_entries,
        Some(&tx_data_raw),
    );
    Some(base64_encode(&final_tx))
}

pub fn derive_create_contract_id(
    network_id: [u8; 32],
    deployer_pk: [u8; 32],
    salt: [u8; 32],
) -> Option<String> {
    use stellar_xdr::curr::{
        AccountId, ContractIdPreimage, ContractIdPreimageFromAddress, Hash, HashIdPreimage,
        HashIdPreimageContractId, Limits, PublicKey, ScAddress, Uint256, WriteXdr,
    };
    let preimage = HashIdPreimage::ContractId(HashIdPreimageContractId {
        network_id: Hash(network_id),
        contract_id_preimage: ContractIdPreimage::Address(ContractIdPreimageFromAddress {
            address: ScAddress::Account(AccountId(PublicKey::PublicKeyTypeEd25519(Uint256(
                deployer_pk,
            )))),
            salt: Uint256(salt),
        }),
    });
    let bytes = preimage.to_xdr(Limits::len(16 * 1024)).ok()?;
    let id = crate::auth::sha256(&bytes);
    Some(stellar_strkey::Contract(id).to_string())
}

fn strkey_to_sc_address(raw: &str) -> Option<stellar_xdr::curr::ScAddress> {
    use stellar_xdr::curr::{AccountId, ContractId, Hash, PublicKey, ScAddress, Uint256};
    if let Ok(pk) = decode_stellar_strkey(raw, Some(StellarAddressKind::Account)) {
        return Some(ScAddress::Account(AccountId(
            PublicKey::PublicKeyTypeEd25519(Uint256(pk)),
        )));
    }
    if let Ok(cid) = decode_stellar_strkey(raw, Some(StellarAddressKind::Contract)) {
        return Some(ScAddress::Contract(ContractId(Hash(cid))));
    }
    None
}

/// The policy constructor's `RailSlots` struct. Rails are configured in `cctp,oft,its` order;
/// a contracttype struct is a symbol-keyed map with its keys sorted.
fn rail_slots_val(rails: &[String]) -> Option<stellar_xdr::curr::ScVal> {
    use stellar_xdr::curr::{ContractId, Hash, ScAddress, ScMap, ScMapEntry, ScSymbol, ScVal};
    if rails.len() > 3 {
        return None;
    }
    let slot = |i: usize| match rails.get(i) {
        Some(r) => decode_stellar_strkey(r, Some(StellarAddressKind::Contract))
            .ok()
            .map(|id| ScVal::Address(ScAddress::Contract(ContractId(Hash(id))))),
        None => Some(ScVal::Void),
    };
    let entries = [("cctp", 0), ("its", 2), ("oft", 1)]
        .into_iter()
        .map(|(name, i)| {
            Some(ScMapEntry {
                key: ScVal::Symbol(ScSymbol(name.try_into().ok()?)),
                val: slot(i)?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(ScVal::Map(Some(ScMap(entries.try_into().ok()?))))
}

#[cfg(test)]
mod rail_slot_tests {
    use super::*;

    #[test]
    fn rail_slots_are_a_sorted_map_with_empty_slots_void() {
        use stellar_xdr::curr::ScVal;
        let rail = stellar_strkey::Contract([1; 32]).to_string().to_string();
        let Some(ScVal::Map(Some(map))) = rail_slots_val(&[rail]) else {
            panic!("expected a map");
        };
        let keys: Vec<String> = map
            .0
            .iter()
            .map(|e| match &e.key {
                ScVal::Symbol(s) => s.0.to_utf8_string_lossy(),
                _ => panic!("expected a symbol key"),
            })
            .collect();
        assert_eq!(keys, ["cctp", "its", "oft"]);
        assert_eq!(map.0[1].val, ScVal::Void);
        assert_eq!(map.0[2].val, ScVal::Void);
    }

    #[test]
    fn rails_read_from_chain_keep_cctp_oft_its_order() {
        let rail = |n: u8| stellar_strkey::Contract([n; 32]).to_string().to_string();
        let rails = [rail(1), rail(2), rail(3)];
        let slots = rail_slots_val(&rails).unwrap();
        assert_eq!(rails_from_slots(&slots).unwrap(), rails);
        let cctp_only = rails_from_slots(&rail_slots_val(&rails[..1]).unwrap()).unwrap();
        assert_eq!(cctp_only, [rail(1), String::new(), String::new()]);
    }
}

#[allow(clippy::too_many_arguments)]
pub async fn try_prepare_create_treasury_xdr(
    soroban_rpc_url: &str,
    signer: &str,
    wasm_hash: [u8; 32],
    salt: [u8; 32],
    admins: &[String],
    operators: &[String],
    epoch: [u8; 32],
    rails: &[String],
) -> Option<(String, String)> {
    use stellar_xdr::curr::{
        AccountId, ContractExecutable, ContractIdPreimage, ContractIdPreimageFromAddress,
        CreateContractArgsV2, Hash, HostFunction, InvokeHostFunctionOp, LedgerEntryData, LedgerKey,
        LedgerKeyAccount, Limits, Memo, Operation, OperationBody, Preconditions, PublicKey,
        ReadXdr, ScAddress, ScBytes, ScVal, ScVec, SequenceNumber, SorobanTransactionData,
        Transaction, TransactionEnvelope, TransactionExt, TransactionV1Envelope, Uint256, VecM,
        WriteXdr,
    };

    let url = soroban_rpc_url.trim();
    if !url.starts_with("https://") && !url.starts_with("http://127.0.0.1") {
        return None;
    }
    if admins.is_empty()
        || admins.len() > 8
        || operators.is_empty()
        || operators.len() > 8
        || rails.is_empty()
        || rails.len() > 3
        || admins[0] != signer
    {
        return None;
    }

    let signer_pk = decode_stellar_strkey(signer, Some(StellarAddressKind::Account)).ok()?;
    let network_id = stellar_testnet_network_hash();
    let expected_contract_id = derive_create_contract_id(network_id, signer_pk, salt)?;

    let mut admin_vals = Vec::with_capacity(admins.len());
    for a in admins {
        admin_vals.push(ScVal::Address(strkey_to_sc_address(a)?));
    }
    let mut op_vals = Vec::with_capacity(operators.len());
    for o in operators {
        op_vals.push(ScVal::Address(strkey_to_sc_address(o)?));
    }
    let rail_slots = rail_slots_val(rails)?;
    let ctor_args: VecM<ScVal> = vec![
        ScVal::Vec(Some(ScVec(admin_vals.try_into().ok()?))),
        ScVal::Vec(Some(ScVec(op_vals.try_into().ok()?))),
        ScVal::Bytes(ScBytes(epoch.to_vec().try_into().ok()?)),
        rail_slots,
    ]
    .try_into()
    .ok()?;

    let limits = Limits::len(128 * 1024);
    let account_key = LedgerKey::Account(LedgerKeyAccount {
        account_id: AccountId(PublicKey::PublicKeyTypeEd25519(Uint256(signer_pk))),
    });
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .ok()?;
    let ledger_req = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "getLedgerEntries",
        "params": { "keys": [account_key.to_xdr_base64(limits.clone()).ok()?] }
    });
    let ledger_resp: serde_json::Value = client
        .post(url)
        .json(&ledger_req)
        .send()
        .await
        .ok()?
        .json()
        .await
        .ok()?;
    let entry_b64 = ledger_resp
        .get("result")?
        .get("entries")?
        .as_array()?
        .first()?
        .get("xdr")?
        .as_str()?;
    let entry_data = LedgerEntryData::from_xdr_base64(entry_b64, limits.clone()).ok()?;
    let seq_num = match entry_data {
        LedgerEntryData::Account(acc) => acc.seq_num.0,
        _ => return None,
    };
    let next_seq = seq_num.checked_add(1)?;

    let preimage = ContractIdPreimage::Address(ContractIdPreimageFromAddress {
        address: ScAddress::Account(AccountId(PublicKey::PublicKeyTypeEd25519(Uint256(
            signer_pk,
        )))),
        salt: Uint256(salt),
    });
    let host_fn = HostFunction::CreateContractV2(CreateContractArgsV2 {
        contract_id_preimage: preimage,
        executable: ContractExecutable::Wasm(Hash(wasm_hash)),
        constructor_args: ctor_args,
    });
    let sim_env = TransactionEnvelope::Tx(TransactionV1Envelope {
        tx: Transaction {
            source_account: stellar_xdr::curr::MuxedAccount::Ed25519(Uint256(signer_pk)),
            fee: 100,
            seq_num: SequenceNumber(next_seq),
            cond: Preconditions::None,
            memo: Memo::None,
            operations: vec![Operation {
                source_account: None,
                body: OperationBody::InvokeHostFunction(InvokeHostFunctionOp {
                    host_function: host_fn.clone(),
                    auth: VecM::default(),
                }),
            }]
            .try_into()
            .ok()?,
            ext: TransactionExt::V0,
        },
        signatures: VecM::default(),
    });
    let sim_req = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "simulateTransaction",
        "params": { "transaction": sim_env.to_xdr_base64(limits.clone()).ok()? }
    });
    let sim_resp: serde_json::Value = client
        .post(url)
        .json(&sim_req)
        .send()
        .await
        .ok()?
        .json()
        .await
        .ok()?;
    let res = sim_resp.get("result")?;
    if res.get("error").is_some_and(|v| !v.is_null()) {
        return None;
    }
    let tx_data = SorobanTransactionData::from_xdr_base64(
        res.get("transactionData")?.as_str()?,
        limits.clone(),
    )
    .ok()?;
    let min_fee = match res.get("minResourceFee")? {
        serde_json::Value::String(s) => s.parse::<u64>().ok()?,
        serde_json::Value::Number(n) => n.as_u64()?,
        _ => return None,
    };
    // Deploying authorizes the create itself; the constructor's `require_auth` hangs under it, or
    // stands alone as the constructor call.
    let HostFunction::CreateContractV2(create) = &host_fn else {
        return None;
    };
    let constructor = contract_call(
        strkey_to_sc_address(&expected_contract_id)?,
        "__constructor",
        create.constructor_args.to_vec(),
        Vec::new(),
    )?;
    let deploy = SorobanAuthorizedFunction::CreateContractV2HostFn(create.clone());
    let returned = res.get("results").and_then(|r| r.get(0)?.get("auth"));
    let auth_entries = checked_auth(returned, |got| {
        let subs = got.sub_invocations.as_slice();
        *got == constructor
            || (got.function == deploy && (subs.is_empty() || subs == [constructor.clone()]))
    })?;
    let final_env = TransactionEnvelope::Tx(TransactionV1Envelope {
        tx: Transaction {
            source_account: stellar_xdr::curr::MuxedAccount::Ed25519(Uint256(signer_pk)),
            fee: capped_tx_fee(min_fee)?,
            seq_num: SequenceNumber(next_seq),
            cond: Preconditions::None,
            memo: Memo::None,
            operations: vec![Operation {
                source_account: None,
                body: OperationBody::InvokeHostFunction(InvokeHostFunctionOp {
                    host_function: host_fn,
                    auth: auth_entries.try_into().ok()?,
                }),
            }]
            .try_into()
            .ok()?,
            ext: TransactionExt::V1(tx_data),
        },
        signatures: VecM::default(),
    });
    Some((final_env.to_xdr_base64(limits).ok()?, expected_contract_id))
}

pub async fn try_prepare_soroban_xdr(
    soroban_rpc_url: &str,
    signer: &str,
    treasury_contract: &str,
    bound: &orbitra_rail_common::BoundIntent,
    rails: &[String],
    oft_endpoint: &str,
    sim_error: &mut String,
) -> Option<String> {
    let operator_scval = encode_sc_address(signer)?;
    let intent_scval = encode_bound_intent_scval(bound)?;
    prepare_invoke(
        soroban_rpc_url,
        signer,
        treasury_contract,
        "dispatch",
        &[operator_scval, intent_scval],
        &[],
        dispatch_operator_fee(signer, treasury_contract, bound, rails, oft_endpoint),
        sim_error,
    )
    .await
}

/// Inverse of `rail_slots_val`: the treasury's rails as `cctp,oft,its`, an unset slot empty.
fn rails_from_slots(slots: &ScVal) -> Option<Vec<String>> {
    let ScVal::Map(Some(map)) = slots else {
        return None;
    };
    ["cctp", "oft", "its"]
        .into_iter()
        .map(|name| {
            let entry = map.0.iter().find(
                |e| matches!(&e.key, ScVal::Symbol(k) if k.0.as_slice() == name.as_bytes()),
            )?;
            Some(match &entry.val {
                ScVal::Address(ScAddress::Contract(id)) => {
                    orbitra_rail_cctp::message::encode_stellar_strkey(
                        StellarAddressKind::Contract,
                        &id.0 .0,
                    )
                }
                _ => String::new(),
            })
        })
        .collect()
}

/// The rails the treasury itself resolves on dispatch, read from its `rails` view.
async fn treasury_rails(
    soroban_rpc_url: &str,
    signer: &str,
    treasury: &str,
) -> Option<Vec<String>> {
    let signer_pk = decode_stellar_strkey(signer, Some(StellarAddressKind::Account)).ok()?;
    let contract_id = decode_stellar_strkey(treasury, Some(StellarAddressKind::Contract)).ok()?;
    // A simulation does not check the sequence number.
    let tx = build_soroban_invoke_tx_xdr(&signer_pk, 100, 1, &contract_id, "rails", &[], &[], None);
    let resp: serde_json::Value = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .ok()?
        .post(soroban_rpc_url.trim())
        .json(&serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "simulateTransaction",
            "params": { "transaction": base64_encode(&tx) }
        }))
        .send()
        .await
        .ok()?
        .json()
        .await
        .ok()?;
    let xdr = resp
        .get("result")?
        .get("results")?
        .get(0)?
        .get("xdr")?
        .as_str()?;
    rails_from_slots(&ScVal::from_xdr_base64(xdr, Limits::len(128 * 1024)).ok()?)
}

/// Reads the real ERC-20 allowance(owner, spender) on Sepolia USDC via eth_call.
pub async fn fetch_sepolia_usdc_allowance(
    rpc_url: &str,
    owner: &str,
    spender: &str,
) -> Result<u128, String> {
    let owner_hex = owner.trim().trim_start_matches("0x").to_ascii_lowercase();
    let spender_hex = spender.trim().trim_start_matches("0x").to_ascii_lowercase();
    let is_addr = |s: &str| s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit());
    if !is_addr(&owner_hex) || !is_addr(&spender_hex) {
        return Err("invalid EVM address for allowance query".to_owned());
    }
    let data = format!("0xdd62ed3e{owner_hex:0>64}{spender_hex:0>64}");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .map_err(|_| "http client build failed".to_owned())?;
    let body = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "eth_call",
        "params": [{"to": orbitra_rail_cctp::message::SEPOLIA_USDC_ERC20, "data": data}, "latest"]
    });
    let resp = client
        .post(rpc_url.trim())
        .json(&body)
        .send()
        .await
        .map_err(|_| "sepolia rpc unreachable".to_owned())?;
    if !resp.status().is_success() {
        return Err("sepolia rpc returned an error status".to_owned());
    }
    let val: serde_json::Value = resp
        .json()
        .await
        .map_err(|_| "sepolia rpc returned invalid json".to_owned())?;
    let hex = val
        .get("result")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| "sepolia rpc result missing".to_owned())?;
    let digits = hex.trim_start_matches("0x");
    if digits.is_empty() || digits.len() > 64 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("sepolia rpc result malformed".to_owned());
    }
    // Clamp anything above u128::MAX (e.g. infinite approvals) to u128::MAX.
    let trimmed = digits.trim_start_matches('0');
    if trimmed.len() > 32 {
        return Ok(u128::MAX);
    }
    if trimmed.is_empty() {
        return Ok(0);
    }
    u128::from_str_radix(trimmed, 16).map_err(|_| "sepolia rpc result malformed".to_owned())
}

/// Record the treasury's USDC balance and ledger before a CCTP burn is signed, durably, keyed by
/// preparation id. The indexer (a separate process) reads it back by the preparation's tx hash.
/// Soroban RPC has no historical reads, so without this a live observation can never check the burn
/// delta. The caller must fail closed on Err (including no database).
pub async fn snapshot_pre_burn(
    cfg: &BackendConfig,
    pool: Option<&sqlx::PgPool>,
    org_id: &str,
    preparation_id: &str,
    burner: &str,
) -> Result<(), String> {
    let pool = pool.ok_or("no durable store for pre-burn snapshot")?;
    let (balance, ledger) = build_cctp_client(cfg)?.read_pre_burn(burner).await?;
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    sqlx::query("SELECT set_config('orbitra.org', $1, true)")
        .bind(org_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    sqlx::query("SET LOCAL ROLE orbitra_runtime")
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    sqlx::query(
        "INSERT INTO orb_burn_snapshot (preparation_id, org_id, burner, asset, balance, ledger_seq) \
         VALUES ($1::uuid, $2::uuid, $3, $4, $5::numeric, $6) ON CONFLICT (preparation_id) DO NOTHING",
    )
    .bind(preparation_id)
    .bind(org_id)
    .bind(burner)
    .bind(crate::treasury::STELLAR_USDC_ASSET_ID)
    .bind(balance.to_string())
    .bind(ledger as i64)
    .execute(&mut *tx)
    .await
    .map_err(|e| e.to_string())?;
    tx.commit().await.map_err(|e| e.to_string())
}

/// A burn is already recorded for this intent when any non-failed dispatch attempt exists on the
/// `burn` network.
/// `Some(true)` = a prior attempt has no tx hash (outcome unknown), `Some(false)` = known burn.
pub fn burn_already_recorded(agg: &IntentAggregate, burn: &NetworkId) -> Option<bool> {
    let prior: Vec<_> = agg
        .attempts
        .iter()
        .filter(|a| {
            a.phase == Phase::Dispatch
                && &a.network == burn
                && a.state != AttemptState::FailedSource
        })
        .collect();
    if prior.is_empty() {
        return None;
    }
    let hashless = prior.iter().any(|a| {
        !(matches!(a.state, AttemptState::Submitted | AttemptState::Finalized)
            && agg.chain_txs.iter().any(|t| &t.network == burn))
    });
    Some(hashless)
}

/// Prior burn attempts for this intent, read from the persisted attempts (written at prepare,
/// before any submit). A lost submit response leaves the attempt without a hash (tx None) so a
/// retry is refused; only an attempt that definitively failed at the source is forgotten.
pub fn recorded_burns(
    agg: &IntentAggregate,
    bound: &orbitra_rail_common::BoundIntent,
) -> Vec<RecordedBurn> {
    let Ok(digest) = intent_digest(bound) else {
        return Vec::new();
    };
    agg.attempts
        .iter()
        .filter(|a| {
            a.phase == Phase::Dispatch
                && a.network == NetworkId::StellarTestnet
                && a.state != AttemptState::FailedSource
        })
        .map(|a| RecordedBurn {
            digest,
            tx_hash: matches!(a.state, AttemptState::Submitted | AttemptState::Finalized)
                .then(|| {
                    agg.chain_txs
                        .iter()
                        .find(|t| t.network == NetworkId::StellarTestnet)
                        .map(|t| t.tx_hash.clone())
                })
                .flatten(),
        })
        .collect()
}

/// Names what a web-created treasury still lacks: USDC, or a CCTP rail bound to it. An unread
/// balance or any other simulation failure stays a plain dependency error.
fn cctp_dispatch_error(
    treasury: &str,
    balance: Option<u64>,
    gross: i128,
    sim_error: &str,
    trace_id: &str,
) -> ApiError {
    if balance.is_some_and(|b| i128::from(b) < gross) {
        return ApiError::treasury_unfunded(treasury, trace_id);
    }
    // #14 is the treasury policy's `Provider` error: its rail refused the call.
    if balance.is_some() && sim_error.contains("Error(Contract, #14)") {
        return ApiError::cctp_rail_missing(treasury, trace_id);
    }
    ApiError::dependency_unavailable(trace_id)
}

#[allow(clippy::too_many_arguments)]
/// Sepolia calls that finish an outbound CCTP transfer: the vault mint, then the first deposit attempt.
pub async fn prepare_destination_payload(
    cfg: &BackendConfig,
    mint: bool,
    stellar_tx_hashes: &[String],
    digest: &str,
    signer: &str,
) -> Option<String> {
    if cfg.rails.vault_evm == [0u8; 20] || cfg.rails.vault_evm == DEFAULT_LOCAL_VAULT_EVM {
        return None;
    }
    let (method, calldata) = if mint {
        let client = build_cctp_client(cfg).ok()?;
        let mut found = None;
        // Only the burn transaction has a message; the reserve hash answers with none.
        for hash in stellar_tx_hashes {
            found = client.fetch_stellar_burn_message(hash).await;
            if found.is_some() {
                break;
            }
        }
        let (message, attestation) = found?;
        (
            "receiveCctp",
            orbitra_rail_cctp::prepare::encode_receive_cctp(&message, &attestation),
        )
    } else {
        ("execute", encode_vault_execute(digest, 1)?)
    };
    Some(encode_evm_json_envelope(
        "eip155:11155111",
        signer,
        &format!("0x{}", hex_lower(&cfg.rails.vault_evm)),
        method,
        "0xaa36a7",
        &calldata,
        digest,
        None,
        None,
        None,
        None,
        None,
        None,
    ))
}

/// Unsigned `mint_and_forward(message, attestation)` for an attested Sepolia burn, signed by
/// whoever relays it. `None` while Circle has not attested the burn.
pub async fn prepare_inbound_mint_payload(
    cfg: &BackendConfig,
    sepolia_tx_hashes: &[String],
    signer: &str,
) -> Option<String> {
    let client = build_cctp_client(cfg).ok()?;
    let mut found = None;
    // The ERC-20 approval hash answers with no message; only the burn does.
    for hash in sepolia_tx_hashes {
        found = client.fetch_sepolia_burn_message(hash).await;
        if found.is_some() {
            break;
        }
    }
    let (message, attestation) = found?;
    let arg = |b: Vec<u8>| {
        ScVal::Bytes(stellar_xdr::curr::ScBytes(b.try_into().ok()?))
            .to_xdr(Limits::none())
            .ok()
    };
    prepare_invoke(
        &cfg.rails.soroban_rpc_url,
        signer,
        STELLAR_FORWARDER,
        "mint_and_forward",
        &[arg(message)?, arg(attestation)?],
        &[],
        None,
        &mut String::new(),
    )
    .await
}

pub fn encode_vault_execute(digest: &str, attempt: u32) -> Option<Vec<u8>> {
    let mut calldata =
        orbitra_rail_cctp::prepare::keccak256(b"execute(bytes32,uint32)")[..4].to_vec();
    calldata.extend_from_slice(&crate::treasury::parse_hex32(digest)?);
    let mut word = [0u8; 32];
    word[28..].copy_from_slice(&attempt.to_be_bytes());
    calldata.extend_from_slice(&word);
    Some(calldata)
}

#[allow(clippy::too_many_arguments)]
pub async fn prepare_dispatch_payload(
    cfg: &BackendConfig,
    agg: &IntentAggregate,
    quote: &Quote,
    quote_hash: [u8; 32],
    t_row: &TreasuryRow,
    signer: &str,
    prep_id: &str,
    now_secs: u64,
    expires_at: &str,
    trace_id: &str,
) -> Result<Option<(Prepared, String)>, ApiError> {
    let strict_live = is_route_live_enabled(cfg, &quote.route);
    let mut normalized_bound = agg.bound.clone();
    if quote.route != RouteId::CctpSepoliaStellarUsdcV1 {
        normalized_bound.network_hash = stellar_testnet_network_hash();
    }

    let prepared_opt = match quote.route {
        RouteId::CctpStellarSepoliaUsdcV1 => {
            let ref_dep = parse_evm_bytes(&cfg.reference_deposit_evm)
                .ok_or_else(|| ApiError::dependency_unavailable(trace_id))?;
            if strict_live && (cfg.rails.vault_evm == [0u8; 20] || ref_dep == [0u8; 20]) {
                return Err(ApiError::dependency_unavailable(trace_id));
            }
            normalized_bound.handler = ref_dep;
            let burn_cfg = OutboundBurnConfig {
                preparation_id: prep_id.to_owned(),
                treasury: t_row.treasury.contract.clone(),
                operator: signer.to_owned(),
                stellar_messenger: STELLAR_MESSENGER.to_owned(),
                stellar_usdc_sac: STELLAR_USDC_SAC.to_owned(),
                source_domain: STELLAR_TESTNET_DOMAIN,
                destination_domain: SEPOLIA_DOMAIN,
                min_finality_threshold: STANDARD_MIN_FINALITY_THRESHOLD,
                vault: cfg.rails.vault_evm,
                reference_deposit: ref_dep,
                expires_at: expires_at.to_owned(),
            };
            let recorded = recorded_burns(agg, &normalized_bound);
            match prepare_burn_once(&normalized_bound, &burn_cfg, now_secs, &recorded) {
                Ok(bundle) => {
                    // Never relabel a payload built from changed terms with the approved digest.
                    if bundle.prepared.digest != agg.intent.digest {
                        return Err(crate::treasury::state_conflict(trace_id));
                    }
                    let unsigned_b64 = bundle.prepared.unsigned.clone();
                    Ok(Some((bundle.prepared, unsigned_b64)))
                }
                // A burn attempt already exists: never prepare a second one; resolve the original.
                Err(CctpError::SecondBurn) if recorded.iter().any(|r| r.tx_hash.is_none()) => {
                    Err(crate::treasury::submission_unknown_err(trace_id))
                }
                Err(CctpError::SecondBurn) => Err(crate::treasury::state_conflict(trace_id)),
                Err(_) if strict_live => Err(ApiError::dependency_unavailable(trace_id)),
                Err(_) => Ok(None),
            }
        }
        RouteId::CctpSepoliaStellarUsdcV1 => {
            let source_eoa = if parse_evm_bytes(signer).is_some() {
                signer.to_owned()
            } else if !cfg.rails.funding_source_eoa.is_empty() {
                cfg.rails.funding_source_eoa.clone()
            } else {
                signer.to_owned()
            };
            let required_allowance = u128::try_from(normalized_bound.gross).unwrap_or(0);
            let current_allowance = if strict_live {
                // Real on-chain read; fail closed if the RPC is unavailable.
                // If live < required_allowance, pass live into prepare_funding so it emits
                // an actionable ERC-20 approve(SEPOLIA_MESSENGER, gross) payload first.
                let live = fetch_sepolia_usdc_allowance(
                    &cfg.rails.sepolia_rpc_url,
                    &source_eoa,
                    SEPOLIA_MESSENGER,
                )
                .await
                .map_err(|_| ApiError::dependency_unavailable(trace_id))?;
                u64::try_from(live).unwrap_or(u64::MAX)
            } else {
                u64::try_from(normalized_bound.gross).unwrap_or(0)
            };
            let params = PrepareFundingParams {
                preparation_id: prep_id.to_owned(),
                allowance_preparation_id: format!("allow-{prep_id}"),
                epoch: normalized_bound.epoch,
                org: normalized_bound.org,
                source_eoa,
                nonce: normalized_bound.nonce,
                current_allowance,
                sepolia_messenger: SEPOLIA_MESSENGER.to_owned(),
                stellar_forwarder: STELLAR_FORWARDER.to_owned(),
                min_finality_threshold: STANDARD_MIN_FINALITY_THRESHOLD,
                now_unix: now_secs,
                expires_at: expires_at.to_owned(),
            };
            let _ = quote_hash;
            let mut funding_quote = quote.clone();
            if !funding_quote.beneficiary.starts_with('C')
                && t_row.treasury.contract.starts_with('C')
            {
                funding_quote.beneficiary = t_row.treasury.contract.clone();
            }
            if let (Ok(g), Ok(f), Ok(m)) = (
                funding_quote.gross.parse::<u128>(),
                funding_quote.fee_cap.parse::<u128>(),
                funding_quote.minimum.parse::<u128>(),
            ) {
                let guaranteed_stellar = g.saturating_sub(f).saturating_mul(10);
                if m > guaranteed_stellar {
                    return Err(ApiError::policy_denied(trace_id));
                }
                if m % 10 != 0 {
                    let rounded = (m / 10) * 10;
                    funding_quote.minimum = rounded.max(10).to_string();
                }
            }
            let _ = required_allowance;
            match prepare_funding(&funding_quote, &params) {
                Ok(mut bundle) => {
                    if let Some(mut allow_prep) = bundle.allowance_prepared.take() {
                        allow_prep.id = prep_id.to_owned();
                        allow_prep.phase = Phase::Approve;
                        allow_prep.digest = agg.intent.digest.clone();
                        let unsigned_b64 =
                            if let Some(decoded) = decode_binary_evm_call(&allow_prep.unsigned) {
                                let gross_s = agg.bound.gross.to_string();
                                let min_s = agg.bound.minimum.to_string();
                                let fee_cap_s = agg.bound.fee_cap.to_string();
                                let nonce_s = hex_prefixed(&agg.bound.nonce);
                                encode_evm_json_envelope(
                                    "eip155:11155111",
                                    &allow_prep.signer,
                                    &decoded.to,
                                    "approve",
                                    &format!("0x{:x}", decoded.chain_id),
                                    &decoded.calldata,
                                    &agg.intent.digest,
                                    Some(&quote.beneficiary),
                                    Some(&gross_s),
                                    Some(&min_s),
                                    Some(&fee_cap_s),
                                    Some(&nonce_s),
                                    Some(&agg.intent.deadline),
                                )
                            } else {
                                allow_prep.unsigned.clone()
                            };
                        allow_prep.unsigned = unsigned_b64.clone();
                        return Ok(Some((allow_prep, unsigned_b64)));
                    }
                    bundle.deposit_prepared.digest = agg.intent.digest.clone();
                    let unsigned_b64 = if let Some(decoded) =
                        decode_binary_evm_call(&bundle.deposit_prepared.unsigned)
                    {
                        let gross_s = agg.bound.gross.to_string();
                        let min_s = agg.bound.minimum.to_string();
                        let fee_cap_s = agg.bound.fee_cap.to_string();
                        let nonce_s = hex_prefixed(&agg.bound.nonce);
                        encode_evm_json_envelope(
                            "eip155:11155111",
                            &bundle.deposit_prepared.signer,
                            &decoded.to,
                            "depositForBurnWithHook",
                            &format!("0x{:x}", decoded.chain_id),
                            &decoded.calldata,
                            &agg.intent.digest,
                            Some(&quote.beneficiary),
                            Some(&gross_s),
                            Some(&min_s),
                            Some(&fee_cap_s),
                            Some(&nonce_s),
                            Some(&agg.intent.deadline),
                        )
                    } else {
                        bundle.deposit_prepared.unsigned.clone()
                    };
                    bundle.deposit_prepared.unsigned = unsigned_b64.clone();
                    Ok(Some((bundle.deposit_prepared, unsigned_b64)))
                }
                Err(_) if strict_live => Err(ApiError::dependency_unavailable(trace_id)),
                Err(_) => Ok(None),
            }
        }
        RouteId::OftStellarSepoliaOrblzV1 => {
            if strict_live
                && (cfg.rails.lz_oft_contract.trim().is_empty()
                    || cfg.rails.lz_sepolia_oft == [0u8; 20])
            {
                return Err(ApiError::dependency_unavailable(trace_id));
            }
            let send_param =
                match OftRail::build_send_param_from_intent(&normalized_bound, now_secs) {
                    Ok(param) => param,
                    Err(_) if strict_live => {
                        return Err(ApiError::dependency_unavailable(trace_id))
                    }
                    Err(_) => return Ok(None),
                };
            let sepolia_peer_hex = lz_hex_prefixed(&cfg.rails.lz_sepolia_oft);
            let route_cfg = OftRouteConfig::default_frozen_for_peers(
                &cfg.rails.lz_oft_contract,
                &sepolia_peer_hex,
            );
            if strict_live {
                let client = build_oft_client(cfg, &agg.intent.org_id)
                    .map_err(|_| ApiError::dependency_unavailable(trace_id))?;
                match client.prepare(normalized_bound.clone()).await {
                    Ok(p) => {
                        let unsigned_b64 = p.unsigned.clone();
                        let prepared = Prepared {
                            id: prep_id.to_owned(),
                            phase: Phase::Dispatch,
                            network: NetworkId::StellarTestnet,
                            signer: signer.to_owned(),
                            unsigned: unsigned_b64.clone(),
                            digest: agg.intent.digest.clone(),
                            expires_at: expires_at.to_owned(),
                        };
                        Ok(Some((prepared, unsigned_b64)))
                    }
                    Err(_) => Err(ApiError::dependency_unavailable(trace_id)),
                }
            } else {
                let quoted_fee = normalized_bound.native_cap;
                let fee = OftMessagingFee {
                    native_fee: quoted_fee,
                    zro_fee: 0,
                };
                let nonce_seq =
                    u64::from_be_bytes(normalized_bound.nonce[..8].try_into().unwrap_or([0; 8]))
                        .max(1);
                if let Ok(packet) = OftRail::validate_and_build_packet(
                    &route_cfg,
                    &send_param,
                    &fee,
                    quoted_fee,
                    normalized_bound.native_cap,
                    nonce_seq,
                    false,
                ) {
                    let mut payload = Vec::with_capacity(24 + packet.len());
                    payload.extend_from_slice(b"SOROBAN/OFT/SEND/2\0");
                    payload.extend_from_slice(&packet);
                    let unsigned_b64 = cctp_b64(&payload);
                    let prepared = Prepared {
                        id: prep_id.to_owned(),
                        phase: Phase::Dispatch,
                        network: NetworkId::StellarTestnet,
                        signer: signer.to_owned(),
                        unsigned: unsigned_b64.clone(),
                        digest: agg.intent.digest.clone(),
                        expires_at: expires_at.to_owned(),
                    };
                    Ok(Some((prepared, unsigned_b64)))
                } else {
                    Ok(None)
                }
            }
        }
        RouteId::ItsStellarSepoliaOrbaxV1 => {
            if cfg.rails.axelar_token_id == [0u8; 32] {
                if strict_live {
                    return Err(ApiError::dependency_unavailable(trace_id));
                }
                return Ok(None);
            }
            if strict_live {
                let client = build_its_client(cfg, &agg.intent.org_id)
                    .map_err(|_| ApiError::dependency_unavailable(trace_id))?;
                let p = client
                    .prepare(normalized_bound.clone())
                    .await
                    .map_err(|_| ApiError::dependency_unavailable(trace_id))?;
                let unsigned_b64 = p.unsigned.clone();
                let prepared = Prepared {
                    id: prep_id.to_owned(),
                    phase: Phase::Dispatch,
                    network: NetworkId::StellarTestnet,
                    signer: signer.to_owned(),
                    unsigned: unsigned_b64.clone(),
                    digest: agg.intent.digest.clone(),
                    expires_at: expires_at.to_owned(),
                };
                Ok(Some((prepared, unsigned_b64)))
            } else {
                let nonce_hex = lz_hex_prefixed(&normalized_bound.nonce);
                let message_id = format!(
                    "axl-msg-{}-{}",
                    nonce_hex.trim_start_matches("0x"),
                    now_secs
                );
                let command_id = axelar_command_id(AXELAR_STELLAR_CHAIN, &message_id);
                let params = ItsPrepareFixtureParams {
                    token_id: cfg.rails.axelar_token_id,
                    command_id,
                    message_id,
                    expected_epoch: normalized_bound.epoch,
                    expected_source_asset: ORBAX_ASSET_ID.to_owned(),
                    expected_destination_asset: ORBAX_ASSET_ID.to_owned(),
                    quoted_xlm_stroops: normalized_bound.native_cap,
                    policy_native_cap: Some(normalized_bound.native_cap),
                    now_unix: now_secs,
                };
                match ItsRail::prepare_fixture(&normalized_bound, &params) {
                    Ok(built) => {
                        let hub = encode_its_hub_transfer_payload(
                            &built.command.token_id,
                            &built.command.sender,
                            &built.command.recipient,
                            built.command.amount,
                            &built.command.data,
                        )
                        .map_err(|_| ApiError::dependency_unavailable(trace_id))?;
                        let mut payload =
                            Vec::with_capacity(24 + built.encoded_command.len() + hub.len());
                        payload.extend_from_slice(b"SOROBAN/ITS/SEND/1\0");
                        payload.extend_from_slice(&built.encoded_command);
                        let _ = ORBAX_DECIMALS;
                        let _ = axelar_hex_prefixed(&built.digest);
                        let _ = cctp_hex_prefixed(&built.digest);
                        let _ = format_utc_rfc3339(now_secs);
                        let unsigned_b64 = cctp_b64(&payload);
                        let prepared = Prepared {
                            id: prep_id.to_owned(),
                            phase: Phase::Dispatch,
                            network: NetworkId::StellarTestnet,
                            signer: signer.to_owned(),
                            unsigned: unsigned_b64.clone(),
                            digest: agg.intent.digest.clone(),
                            expires_at: expires_at.to_owned(),
                        };
                        Ok(Some((prepared, unsigned_b64)))
                    }
                    Err(_) => Ok(None),
                }
            }
        }
    }?;

    if strict_live && quote.route != RouteId::CctpSepoliaStellarUsdcV1 {
        if let Some((mut prepared, _)) = prepared_opt {
            let mut sim_error = String::new();
            // The operator fee must name this treasury's own OFT/ITS rail, not the default one.
            let rails = if quote.route == RouteId::CctpStellarSepoliaUsdcV1 {
                Vec::new()
            } else {
                treasury_rails(&cfg.rails.soroban_rpc_url, signer, &t_row.treasury.contract)
                    .await
                    .unwrap_or_default()
            };
            if let Some(xdr_b64) = try_prepare_soroban_xdr(
                &cfg.rails.soroban_rpc_url,
                signer,
                &t_row.treasury.contract,
                &normalized_bound,
                &rails,
                &cfg.rails.lz_stellar_endpoint,
                &mut sim_error,
            )
            .await
            {
                prepared.unsigned = xdr_b64.clone();
                return Ok(Some((prepared, xdr_b64)));
            }
            let unsigned = prepared.unsigned.clone();
            // Never hand out a non-signable placeholder payload in TESTNET (AUD fail-closed).
            let _ = unsigned;
            if quote.route == RouteId::CctpStellarSepoliaUsdcV1 {
                let treasury = &t_row.treasury.contract;
                let balance = match build_cctp_client(cfg) {
                    Ok(client) => client.read_pre_burn(treasury).await.ok().map(|(b, _)| b),
                    Err(_) => None,
                };
                return Err(cctp_dispatch_error(
                    treasury,
                    balance,
                    normalized_bound.gross,
                    &sim_error,
                    trace_id,
                ));
            }
            return Err(ApiError::dependency_unavailable(trace_id));
        }
    }
    Ok(prepared_opt)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::treasury::{action_code, DEFAULT_EPOCH_HEX};
    use orbitra_rail_common::{BoundIntent, Intent, Status};
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn spawn_http_mock(body: &str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let addr = listener.local_addr().unwrap();
        let body_owned = body.to_owned();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 2048];
                let _ = stream.read(&mut buf);
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body_owned.len(),
                    body_owned
                );
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.flush();
            }
        });
        format!("http://{addr}")
    }

    #[test]
    fn sepolia_allowance_reads_real_eth_call_result_and_rejects_bad_input() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let owner = "0x45dd6fda83940b98a5a368fc9971ef84b5c6467b";
        let spender = "0x8fe6b999dc680ccfdd5bf7eb0974218be2542daa";

        let url = spawn_http_mock(&format!(
            r#"{{"jsonrpc":"2.0","id":1,"result":"0x{:064x}"}}"#,
            3_000_000u64
        ));
        let got = rt
            .block_on(fetch_sepolia_usdc_allowance(&url, owner, spender))
            .expect("allowance");
        assert_eq!(got, 3_000_000u128);

        let url_inf = spawn_http_mock(&format!(
            r#"{{"jsonrpc":"2.0","id":1,"result":"0x{}"}}"#,
            "f".repeat(64)
        ));
        let inf = rt
            .block_on(fetch_sepolia_usdc_allowance(&url_inf, owner, spender))
            .expect("infinite allowance clamps");
        assert_eq!(inf, u128::MAX);

        let url_bad = spawn_http_mock(r#"{"jsonrpc":"2.0","id":1,"error":{"code":-32000}}"#);
        assert!(rt
            .block_on(fetch_sepolia_usdc_allowance(&url_bad, owner, spender))
            .is_err());
        assert!(rt
            .block_on(fetch_sepolia_usdc_allowance(
                "http://127.0.0.1:1",
                "0x12",
                spender
            ))
            .is_err());
    }

    #[test]
    fn testnet_routes_and_live_quote_and_burn_preparation_work_end_to_end() {
        let iris_url = spawn_http_mock(r#"[{"minimumFee":2500}]"#);
        let mut cfg = BackendConfig::default();
        cfg.rails.mode = "TESTNET".to_owned();
        cfg.rails
            .routes_enabled
            .insert("cctp-stellar-sepolia-usdc-v1".to_owned());
        cfg.rails.iris_base_url = iris_url;
        cfg.rails.vault_evm = [0x55; 20];
        cfg.reference_deposit_evm = "0x3434343434343434343434343434343434343434".to_owned();

        let caps = static_route_capabilities(&cfg, "2026-12-18T10:00:00Z");
        let cctp_out = caps
            .iter()
            .find(|c| c.route == RouteId::CctpStellarSepoliaUsdcV1)
            .unwrap();
        assert!(cctp_out.available);
        let oft_out = caps
            .iter()
            .find(|c| c.route == RouteId::OftStellarSepoliaOrblzV1)
            .unwrap();
        assert!(!oft_out.available);

        let rt = tokio::runtime::Runtime::new().unwrap();
        let req = QuoteRequest {
            treasury_id: "11111111-1111-4111-8111-100000000001".to_owned(),
            account_id: "11111111-1111-4111-8111-200000000001".to_owned(),
            route: RouteId::CctpStellarSepoliaUsdcV1,
            asset: STELLAR_USDC_ASSET_ID.to_owned(),
            gross: "10000000".to_owned(),
            beneficiary: "0x1212121212121212121212121212121212121212".to_owned(),
            action: Action::ReferenceDeposit,
        };
        let live_fees = rt
            .block_on(fetch_live_quote_fees(
                &cfg,
                &req,
                "11111111-1111-4111-8111-111111111111",
            ))
            .unwrap()
            .expect("enabled route fetches iris fee");
        assert_eq!(live_fees.token_fee, 25_000);

        let mut agg = IntentAggregate {
            row_no: 1,
            intent: Intent {
                id: "11111111-1111-4111-8111-500000000001".to_owned(),
                org_id: "11111111-1111-4111-8111-111111111111".to_owned(),
                treasury_id: req.treasury_id.clone(),
                quote_id: "11111111-1111-4111-8111-300000000001".to_owned(),
                policy_id: "11111111-1111-4111-8111-400000000001".to_owned(),
                proposer_id: "11111111-1111-4111-8111-600000000001".to_owned(),
                nonce: DEFAULT_EPOCH_HEX.to_owned(),
                digest: DEFAULT_EPOCH_HEX.to_owned(),
                deadline: "2026-12-20T00:00:00Z".to_owned(),
                status: Status::Reserved,
                revision: 1,
            },
            bound: BoundIntent {
                epoch: [0x11; 32],
                org: [0x11; 16],
                treasury: "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAD2KM".to_owned(),
                network_hash: stellar_testnet_network_hash(),
                version: 1,
                policy_hash: [0x22; 32],
                proposer: "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF".to_owned(),
                grant_id: [0x33; 32],
                route: 1,
                chain_id: 11_155_111,
                source_asset: STELLAR_USDC_ASSET_ID.to_owned(),
                destination_asset: SEPOLIA_USDC_ASSET_ID.to_owned(),
                gross: 10_000_000,
                beneficiary: [0x12; 20],
                action: action_code(&Action::ReferenceDeposit),
                handler: [0x34; 20],
                minimum: 990_000,
                fee_cap: 100_000,
                native_cap: 5_000_000,
                quote_hash: [0x44; 32],
                nonce: [0x55; 32],
                deadline: 1_900_000_000,
            },
            assisted_funding: false,
            transitions: Vec::new(),
            approvals: Default::default(),
            reservation: None,
            attempts: Vec::new(),
            chain_txs: Vec::new(),
            provider_message: None,
            receipt: None,
            dest_actions: Vec::new(),
            recovery_claims: Vec::new(),
            funded_at_secs: None,
            action_failed: false,
            last_action_attempt: 0,
            proposer_auth: None,
        };
        agg.intent.digest = crate::intents::compute_intent_digest(&agg.bound);
        let t_row = TreasuryRow {
            row_no: 1,
            treasury: orbitra_rail_common::Treasury {
                id: req.treasury_id.clone(),
                org_id: agg.intent.org_id.clone(),
                name: "Live CCTP".to_owned(),
                contract: agg.bound.treasury.clone(),
                epoch: DEFAULT_EPOCH_HEX.to_owned(),
                paused: false,
                created_at: "2026-12-18T00:00:00Z".to_owned(),
            },
            admins: vec![agg.bound.proposer.clone()],
            operators: vec![agg.bound.proposer.clone()],
            spend_suppressed: false,
            lifetime_dispatched_by_asset: Default::default(),
            daily_used_by_asset_day: Default::default(),
        };
        let quote = Quote {
            capacity: None,
            id: agg.intent.quote_id.clone(),
            org_id: agg.intent.org_id.clone(),
            treasury_id: req.treasury_id,
            account_id: req.account_id,
            route: RouteId::CctpStellarSepoliaUsdcV1,
            asset: STELLAR_USDC_ASSET_ID.to_owned(),
            gross: "10000000".to_owned(),
            beneficiary: "0x1212121212121212121212121212121212121212".to_owned(),
            action: Action::ReferenceDeposit,
            destination_asset: SEPOLIA_USDC_ASSET_ID.to_owned(),
            fee: "25000".to_owned(),
            fee_cap: "100000".to_owned(),
            native_asset: "stellar:testnet/native/XLM".to_owned(),
            native_cap: "5000000".to_owned(),
            minimum: "990000".to_owned(),
            expires_at: "2026-12-20T00:00:00Z".to_owned(),
            snapshot: DEFAULT_EPOCH_HEX.to_owned(),
        };
        // AUD-29/30: an ordinary TESTNET prepare, minimum in message units, signs the approved terms.
        let mut live_cfg = cfg.clone();
        live_cfg.rails.soroban_rpc_url = mock_rpc_with_auth(&[]);
        let (prepared, _) = rt
            .block_on(prepare_dispatch_payload(
                &live_cfg,
                &agg,
                &quote,
                [0x44; 32],
                &t_row,
                &agg.bound.proposer,
                "11111111-1111-4111-8111-700000000001",
                1_800_000_000,
                "2026-12-20T00:00:00Z",
                "0x01",
            ))
            .expect("ordinary TESTNET prepare succeeds")
            .expect("signable payload");
        assert_eq!(prepared.digest, agg.intent.digest);

        // TESTNET strict-live without a reachable Soroban RPC must fail closed (no non-signable payload).
        let mut dead_cfg = cfg.clone();
        dead_cfg.rails.soroban_rpc_url = "http://127.0.0.1:1".to_owned();
        let strict_err = rt
            .block_on(prepare_dispatch_payload(
                &dead_cfg,
                &agg,
                &quote,
                [0x44; 32],
                &t_row,
                &agg.bound.proposer,
                "11111111-1111-4111-8111-700000000001",
                1_800_000_000,
                "2026-12-20T00:00:00Z",
                "0x01",
            ))
            .expect_err("strict live must not return a non-signable raw payload");
        assert_eq!(
            strict_err.status,
            axum::http::StatusCode::SERVICE_UNAVAILABLE
        );

        // AUD-30: terms that no longer match the approved digest are refused, not relabelled.
        let mut drifted = agg.clone();
        drifted.intent.digest = DEFAULT_EPOCH_HEX.to_owned();
        let mut local_only = cfg.clone();
        local_only.rails.routes_enabled.clear();
        let refused = rt
            .block_on(prepare_dispatch_payload(
                &local_only,
                &drifted,
                &quote,
                [0x44; 32],
                &t_row,
                &agg.bound.proposer,
                "11111111-1111-4111-8111-700000000001",
                1_800_000_000,
                "2026-12-20T00:00:00Z",
                "0x01",
            ))
            .expect_err("drifted terms must not be prepared");
        assert_eq!(refused.status, axum::http::StatusCode::CONFLICT);

        // LOCAL simulation still builds the deterministic SOROBAN/CCTP/BURN/1 payload.
        let mut local_cfg = cfg.clone();
        local_cfg.rails.mode = "LOCAL".to_owned();
        local_cfg.rails.routes_enabled.clear();
        let (prepared, _) = rt
            .block_on(prepare_dispatch_payload(
                &local_cfg,
                &agg,
                &quote,
                [0x44; 32],
                &t_row,
                &agg.bound.proposer,
                "11111111-1111-4111-8111-700000000001",
                1_800_000_000,
                "2026-12-20T00:00:00Z",
                "0x01",
            ))
            .unwrap()
            .expect("prepares real SOROBAN/CCTP/BURN/1 payload");
        assert!(prepared.unsigned.starts_with("U09ST0JBTi9DQ1RQL0JVUk4vMQ"));

        // Retry after a lost submit response must not burn twice (burn_once guard).
        let attempt =
            |state: orbitra_rail_common::AttemptState| orbitra_rail_common::ExecutionAttempt {
                id: "11111111-1111-4111-8111-700000000001".to_owned(),
                org_id: agg.intent.org_id.clone(),
                intent_id: agg.intent.id.clone(),
                phase: Phase::Dispatch,
                sequence: 1,
                signer: agg.bound.proposer.clone(),
                network: NetworkId::StellarTestnet,
                unsigned_hash: "0x00".to_owned(),
                expires_at: "2026-12-20T00:00:00Z".to_owned(),
                state,
            };
        let retry = |a: &IntentAggregate| {
            rt.block_on(prepare_dispatch_payload(
                &local_cfg,
                a,
                &quote,
                [0x44; 32],
                &t_row,
                &a.bound.proposer,
                "11111111-1111-4111-8111-700000000002",
                1_800_000_000,
                "2026-12-20T00:00:00Z",
                "0x01",
            ))
        };
        for st in [
            orbitra_rail_common::AttemptState::Prepared,
            orbitra_rail_common::AttemptState::SubmissionUnknown,
        ] {
            let mut again = agg.clone();
            again.attempts.push(attempt(st));
            let err = retry(&again).expect_err("unknown burn must block a second prepare");
            assert_eq!(err.status, axum::http::StatusCode::CONFLICT);
            assert!(format!("{:?}", err.body.code).contains("SubmissionUnknown"));
        }
        let mut submitted = agg.clone();
        submitted
            .attempts
            .push(attempt(orbitra_rail_common::AttemptState::Submitted));
        assert!(retry(&submitted).is_err());
        // A definitive source failure is the only state that frees the intent for a new burn.
        let mut failed = agg.clone();
        failed
            .attempts
            .push(attempt(orbitra_rail_common::AttemptState::FailedSource));
        assert!(retry(&failed).unwrap().is_some());
    }

    #[test]
    fn inbound_cctp_dispatch_unwraps_binary_evm_call_to_eip1193_json() {
        let mut cfg = BackendConfig::default();
        cfg.rails.mode = "LOCAL".to_owned();
        let beneficiary_g = "GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5";
        let treasury_c = "CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ";
        let quote = Quote {
            capacity: None,
            id: "01900000-0000-7000-8000-000000000099".to_owned(),
            org_id: "01900000-0000-7000-8000-000000000010".to_owned(),
            treasury_id: "01900000-0000-7000-8000-000000000020".to_owned(),
            account_id: "01900000-0000-7000-8000-000000000030".to_owned(),
            route: RouteId::CctpSepoliaStellarUsdcV1,
            asset: SEPOLIA_USDC_ASSET_ID.to_owned(),
            gross: "1000000".to_owned(),
            beneficiary: treasury_c.to_owned(),
            action: Action::Transfer,
            destination_asset: STELLAR_USDC_ASSET_ID.to_owned(),
            fee: "0".to_owned(),
            fee_cap: "10000".to_owned(),
            native_asset: "eip155:11155111/native/ETH".to_owned(),
            native_cap: "100000000000000".to_owned(),
            minimum: "9900000".to_owned(),
            expires_at: "2026-12-18T12:00:00Z".to_owned(),
            snapshot: "0xaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
                .to_owned(),
        };
        let bound = BoundIntent {
            epoch: [1u8; 32],
            org: [2u8; 16],
            treasury: treasury_c.to_owned(),
            network_hash: stellar_testnet_network_hash(),
            version: 1,
            policy_hash: [3u8; 32],
            proposer: "0x1111111111111111111111111111111111111111".to_owned(),
            grant_id: [0u8; 32],
            route: 2,
            chain_id: 11_155_111,
            source_asset: quote.asset.clone(),
            destination_asset: quote.destination_asset.clone(),
            gross: 1_000_000,
            beneficiary: [0u8; 20],
            action: 0,
            handler: [0u8; 20],
            minimum: 10_000_000,
            fee_cap: 10_000,
            native_cap: 100_000_000_000_000,
            quote_hash: [4u8; 32],
            nonce: [5u8; 32],
            deadline: 1_797_600_000,
        };
        let intent = Intent {
            id: "01900000-0000-7000-8000-000000000089".to_owned(),
            org_id: quote.org_id.clone(),
            treasury_id: quote.treasury_id.clone(),
            quote_id: quote.id.clone(),
            policy_id: "01900000-0000-7000-8000-000000000040".to_owned(),
            proposer_id: "01900000-0000-7000-8000-000000000001".to_owned(),
            nonce: "0x0505050505050505050505050505050505050505050505050505050505050505".to_owned(),
            digest: "0x0606060606060606060606060606060606060606060606060606060606060606".to_owned(),
            deadline: "2026-12-18T12:00:00Z".to_owned(),
            status: Status::Authorized,
            revision: 1,
        };
        let agg = IntentAggregate {
            row_no: 1,
            intent,
            bound,
            assisted_funding: false,
            transitions: Vec::new(),
            approvals: std::collections::BTreeMap::new(),
            reservation: None,
            attempts: Vec::new(),
            chain_txs: Vec::new(),
            provider_message: None,
            receipt: None,
            dest_actions: Vec::new(),
            recovery_claims: Vec::new(),
            funded_at_secs: None,
            action_failed: false,
            last_action_attempt: 0,
            proposer_auth: None,
        };
        let t_row = TreasuryRow {
            row_no: 1,
            treasury: orbitra_rail_common::Treasury {
                id: quote.treasury_id.clone(),
                org_id: quote.org_id.clone(),
                name: "Test".to_owned(),
                contract: treasury_c.to_owned(),
                epoch: DEFAULT_EPOCH_HEX.to_owned(),
                paused: false,
                created_at: "2026-12-17T00:00:00Z".to_owned(),
            },
            admins: vec![beneficiary_g.to_owned()],
            operators: vec![beneficiary_g.to_owned()],
            spend_suppressed: false,
            lifetime_dispatched_by_asset: std::collections::BTreeMap::new(),
            daily_used_by_asset_day: std::collections::BTreeMap::new(),
        };
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("rt");
        let (prepared, _) = rt
            .block_on(prepare_dispatch_payload(
                &cfg,
                &agg,
                &quote,
                [4u8; 32],
                &t_row,
                "0x1111111111111111111111111111111111111111",
                "01900000-0000-7000-8000-000000000098",
                1_797_500_000,
                "2026-12-18T00:10:00Z",
                "tr-cctp-inbound",
            ))
            .expect("prepare inbound")
            .expect("produces EIP-1193 JSON envelope");
        let raw_json = base64_decode(&prepared.unsigned).expect("valid base64");
        let parsed: serde_json::Value = serde_json::from_slice(&raw_json).expect("valid json");
        assert_eq!(parsed["network"], "eip155:11155111");
        assert_eq!(parsed["method"], "depositForBurnWithHook");
        assert_eq!(parsed["chainId"], "0xaa36a7");
        assert_eq!(parsed["value"], "0x0");
        assert_eq!(parsed["to"], SEPOLIA_MESSENGER);
        assert_eq!(parsed["contractTarget"], SEPOLIA_MESSENGER);
        assert!(parsed["data"].as_str().is_some_and(|d| d.starts_with("0x")));
        assert_eq!(parsed["recipient"], treasury_c);
        // A62 RISK-11: the payload this function really produced decodes to the approved intent.
        crate::prep_r3::verify_signing_payload(
            &prepared.unsigned,
            &crate::prep_r3::PayloadExpectation {
                bound: &agg.bound,
                quote: &quote,
                intent: &agg.intent,
                signer: "0x1111111111111111111111111111111111111111",
                treasury_contract: treasury_c,
                soroban_method: "dispatch",
            },
        )
        .expect("real inbound envelope matches approved intent");
    }

    #[test]
    fn cctp_dispatch_error_names_the_missing_funds_or_rail() {
        let provider = "HostError: Error(Contract, #14)";
        let text = |balance, sim: &str| {
            format!(
                "{:?}",
                cctp_dispatch_error("CTREASURY", balance, 10, sim, "t")
            )
        };
        assert!(text(Some(9), provider).contains("holds too little USDC"));
        assert!(text(Some(10), provider).contains("wire-cctp-rail.sh CTREASURY"));
        assert!(text(Some(10), "Error(Contract, #4)").contains("required service"));
        assert!(text(None, provider).contains("required service"));
    }

    #[test]
    fn try_prepare_soroban_xdr_assembles_envelope_from_mock_rpc() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock soroban rpc");
        let port = listener.local_addr().unwrap().port();
        let entry_raw = vec![0u8; 56];
        let entry_b64 = base64_encode(&entry_raw);
        let tx_data_b64 = base64_encode(&[0u8; 24]);
        std::thread::spawn(move || {
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().expect("accept");
                let mut buf = vec![0u8; 8192];
                let n = stream.read(&mut buf).expect("read");
                let req = String::from_utf8_lossy(&buf[..n]);
                let body = if req.contains("getLedgerEntries") {
                    format!(
                        r#"{{"jsonrpc":"2.0","id":1,"result":{{"entries":[{{"xdr":"{entry_b64}"}}]}}}}"#
                    )
                } else {
                    format!(
                        r#"{{"jsonrpc":"2.0","id":2,"result":{{"minResourceFee":"25000","transactionData":"{tx_data_b64}","results":[{{"auth":[]}}]}}}}"#
                    )
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                stream.write_all(resp.as_bytes()).expect("write");
            }
        });
        let bound = BoundIntent {
            epoch: [1u8; 32],
            org: [2u8; 16],
            treasury: "CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ".to_owned(),
            network_hash: stellar_testnet_network_hash(),
            version: 1,
            policy_hash: [3u8; 32],
            proposer: "GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5".to_owned(),
            grant_id: [0u8; 32],
            route: 1,
            chain_id: 11_155_111,
            source_asset: STELLAR_USDC_ASSET_ID.to_owned(),
            destination_asset: SEPOLIA_USDC_ASSET_ID.to_owned(),
            gross: 10_000_000,
            beneficiary: [0x12u8; 20],
            action: 1,
            handler: [0x34u8; 20],
            minimum: 9_900_000,
            fee_cap: 100_000,
            native_cap: 500_000,
            quote_hash: [4u8; 32],
            nonce: [5u8; 32],
            deadline: 1_797_600_000,
        };
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("rt");
        let xdr_b64 = rt
            .block_on(try_prepare_soroban_xdr(
                &format!("http://127.0.0.1:{port}"),
                "GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5",
                "CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ",
                &bound,
                &[],
                DEFAULT_LZ_ENDPOINT_STELLAR,
                &mut String::new(),
            ))
            .expect("assembled XDR");
        let raw = base64_decode(&xdr_b64).expect("base64");
        assert!(raw.len() > 64);
        assert_eq!(&raw[0..4], &2u32.to_be_bytes());
    }

    #[test]
    fn try_prepare_soroban_invoke_xdr_supports_governance_and_funding_calls() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock soroban rpc");
        let port = listener.local_addr().unwrap().port();
        let entry_raw = vec![0u8; 56];
        let entry_b64 = base64_encode(&entry_raw);
        let tx_data_b64 = base64_encode(&[0u8; 24]);
        std::thread::spawn(move || {
            for _ in 0..18 {
                let (mut stream, _) = listener.accept().expect("accept");
                let mut buf = vec![0u8; 8192];
                let n = stream.read(&mut buf).expect("read");
                let req = String::from_utf8_lossy(&buf[..n]);
                let body = if req.contains("getLedgerEntries") {
                    format!(
                        r#"{{"jsonrpc":"2.0","id":1,"result":{{"entries":[{{"xdr":"{entry_b64}"}}]}}}}"#
                    )
                } else {
                    format!(
                        r#"{{"jsonrpc":"2.0","id":2,"result":{{"minResourceFee":"18000","transactionData":"{tx_data_b64}","results":[{{"auth":[]}}]}}}}"#
                    )
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                stream.write_all(resp.as_bytes()).expect("write");
            }
        });
        let admin = "GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5";
        let contract = "CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ";
        let url = format!("http://127.0.0.1:{port}");
        let admin_sc = encode_sc_address(admin).expect("admin");
        let grant_sc = encode_sc_grant(&[7u8; 32], admin, 1, b"USDC", 1_000_000, 1_800_000_000)
            .expect("grant");
        let rules_sc = encode_sc_rules(
            1_797_000_000,
            1_800_000_000,
            b"USDC",
            &[1],
            &[vec![0x11; 20]],
            &[1],
            5_000_000,
            10_000_000,
            20_000_000,
            100_000,
            500_000,
            10,
            1,
            &[admin.to_owned()],
        )
        .expect("rules");
        let sample_bound = orbitra_rail_common::BoundIntent {
            epoch: [0x11; 32],
            org: [0x22; 16],
            treasury: contract.to_owned(),
            network_hash: [0x33; 32],
            version: 1,
            policy_hash: [0x44; 32],
            proposer: admin.to_owned(),
            grant_id: [0u8; 32],
            route: 1,
            chain_id: 11_155_111,
            source_asset: "USDC".to_owned(),
            destination_asset: "USDC".to_owned(),
            gross: 10_000_000,
            beneficiary: [0x55; 20],
            action: 1,
            handler: [0x66; 20],
            minimum: 990_000,
            fee_cap: 100_000,
            native_cap: 500_000,
            quote_hash: [0x77; 32],
            nonce: [0x88; 32],
            deadline: 1_800_000_000,
        };
        let bound_sc = encode_bound_intent_scval(&sample_bound).expect("bound");
        let cases: [(&str, Vec<Vec<u8>>); 9] = [
            (
                "approve_funding",
                vec![
                    admin_sc.clone(),
                    encode_sc_bytes(&[9u8; 32]),
                    encode_sc_u64(1_800_000_000),
                ],
            ),
            ("set_pause", vec![admin_sc.clone(), encode_sc_bool(true)]),
            ("revoke", vec![admin_sc.clone(), encode_sc_u32(2)]),
            (
                "remove",
                vec![admin_sc.clone(), encode_sc_bytes(&[7u8; 32])],
            ),
            ("delegate", vec![admin_sc.clone(), grant_sc]),
            (
                "activate",
                vec![admin_sc.clone(), encode_sc_u32(1), rules_sc],
            ),
            (
                "approve",
                vec![
                    admin_sc.clone(),
                    bound_sc.clone(),
                    encode_sc_u64(1_800_000_000),
                ],
            ),
            ("reserve", vec![admin_sc.clone(), bound_sc]),
            ("void", vec![admin_sc, encode_sc_bytes(&[0x99; 32])]),
        ];
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("rt");
        for (fn_name, args) in cases {
            let xdr_b64 = rt
                .block_on(try_prepare_soroban_invoke_xdr(
                    &url, admin, contract, fn_name, &args,
                ))
                .expect("assembled governance XDR");
            let raw = base64_decode(&xdr_b64).expect("base64");
            assert_eq!(&raw[0..4], &2u32.to_be_bytes());
            assert!(raw.windows(fn_name.len()).any(|w| w == fn_name.as_bytes()));
        }
    }

    #[test]
    fn dep_01_to_05_create_treasury_xdr_canonical_and_fail_closed() {
        use stellar_xdr::curr::{
            AccountEntry, AccountEntryExt, AccountId, HostFunction, LedgerEntryData, Limits,
            OperationBody, PublicKey, ReadXdr, SequenceNumber, SorobanResources,
            SorobanTransactionData, SorobanTransactionDataExt, String32, Thresholds,
            TransactionEnvelope, Uint256, WriteXdr,
        };
        let admin = "GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5";
        let op = "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF";
        let rail = "CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ";
        let admin_pk = decode_stellar_strkey(admin, Some(StellarAddressKind::Account)).unwrap();
        let net = stellar_testnet_network_hash();
        let salt_a = [0x11u8; 32];
        let salt_b = [0x12u8; 32];
        let cid_a1 = derive_create_contract_id(net, admin_pk, salt_a).expect("cid a1");
        let cid_a2 = derive_create_contract_id(net, admin_pk, salt_a).expect("cid a2");
        let cid_b = derive_create_contract_id(net, admin_pk, salt_b).expect("cid b");
        assert!(cid_a1.starts_with('C') && cid_a1.len() == 56);
        assert_eq!(cid_a1, cid_a2);
        assert_ne!(cid_a1, cid_b);

        let limits = Limits::len(128 * 1024);
        let entry_b64 = LedgerEntryData::Account(AccountEntry {
            account_id: AccountId(PublicKey::PublicKeyTypeEd25519(Uint256(admin_pk))),
            balance: 1_000_000_000,
            seq_num: SequenceNumber(41),
            num_sub_entries: 0,
            inflation_dest: None,
            flags: 0,
            home_domain: String32::default(),
            thresholds: Thresholds([1, 0, 0, 0]),
            signers: Default::default(),
            ext: AccountEntryExt::V0,
        })
        .to_xdr_base64(limits.clone())
        .unwrap();
        let tx_data_b64 = SorobanTransactionData {
            ext: SorobanTransactionDataExt::V0,
            resources: SorobanResources {
                footprint: Default::default(),
                instructions: 100_000,
                disk_read_bytes: 512,
                write_bytes: 512,
            },
            resource_fee: 42_000,
        }
        .to_xdr_base64(limits.clone())
        .unwrap();

        // Happy path (DEP-01/DEP-02): builds valid CreateContractV2 with 4 constructor args.
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock rpc");
        let port = listener.local_addr().unwrap().port();
        let entry_b64_ok = entry_b64.clone();
        std::thread::spawn(move || {
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().expect("accept");
                let mut buf = vec![0u8; 16384];
                let n = stream.read(&mut buf).expect("read");
                let req = String::from_utf8_lossy(&buf[..n]);
                let body = if req.contains("getLedgerEntries") {
                    format!(
                        r#"{{"jsonrpc":"2.0","id":1,"result":{{"entries":[{{"xdr":"{entry_b64_ok}"}}]}}}}"#
                    )
                } else {
                    format!(
                        r#"{{"jsonrpc":"2.0","id":2,"result":{{"minResourceFee":"42000","transactionData":"{tx_data_b64}","results":[{{"auth":[]}}]}}}}"#
                    )
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                stream.write_all(resp.as_bytes()).expect("write");
            }
        });
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("rt");
        let (xdr_b64, got_cid) = rt
            .block_on(try_prepare_create_treasury_xdr(
                &format!("http://127.0.0.1:{port}"),
                admin,
                [0xaa; 32],
                salt_a,
                &[admin.to_owned()],
                &[op.to_owned()],
                [0xbb; 32],
                &[rail.to_owned()],
            ))
            .expect("create treasury xdr");
        assert_eq!(got_cid, cid_a1);
        let parsed = TransactionEnvelope::from_xdr_base64(&xdr_b64, limits).expect("decode env");
        match parsed {
            TransactionEnvelope::Tx(v1) => {
                assert_eq!(v1.tx.seq_num.0, 42);
                assert_eq!(v1.tx.fee, 42_100);
                match &v1.tx.operations.as_slice()[0].body {
                    OperationBody::InvokeHostFunction(inv) => match &inv.host_function {
                        HostFunction::CreateContractV2(args) => {
                            assert_eq!(args.constructor_args.len(), 4);
                        }
                        _ => panic!("expected CreateContractV2"),
                    },
                    _ => panic!("expected InvokeHostFunction"),
                }
            }
            _ => panic!("expected Tx V1"),
        }

        // Simulation error (DEP-04) fails closed returning None.
        let err_listener = TcpListener::bind("127.0.0.1:0").expect("bind err rpc");
        let err_port = err_listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for _ in 0..2 {
                let (mut stream, _) = err_listener.accept().expect("accept");
                let mut buf = vec![0u8; 16384];
                let n = stream.read(&mut buf).expect("read");
                let req = String::from_utf8_lossy(&buf[..n]);
                let body = if req.contains("getLedgerEntries") {
                    format!(
                        r#"{{"jsonrpc":"2.0","id":1,"result":{{"entries":[{{"xdr":"{entry_b64}"}}]}}}}"#
                    )
                } else {
                    r#"{"jsonrpc":"2.0","id":2,"result":{"error":"Missing wasm entry"}}"#.to_owned()
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                stream.write_all(resp.as_bytes()).expect("write");
            }
        });
        let sim_err = rt.block_on(try_prepare_create_treasury_xdr(
            &format!("http://127.0.0.1:{err_port}"),
            admin,
            [0xaa; 32],
            salt_a,
            &[admin.to_owned()],
            &[op.to_owned()],
            [0xbb; 32],
            &[rail.to_owned()],
        ));
        assert!(sim_err.is_none());

        // Signer mismatch (DEP-05) fails closed before any RPC call.
        assert!(rt
            .block_on(try_prepare_create_treasury_xdr(
                &format!("http://127.0.0.1:{err_port}"),
                op,
                [0xaa; 32],
                salt_a,
                &[admin.to_owned()],
                &[op.to_owned()],
                [0xbb; 32],
                &[rail.to_owned()],
            ))
            .is_none());
    }

    #[test]
    fn inbound_cctp_strict_live_preserves_signer_and_returns_approve_when_allowance_insufficient() {
        let mut cfg = BackendConfig::default();
        cfg.rails.mode = "TESTNET".to_owned();
        cfg.rails
            .routes_enabled
            .insert("cctp-sepolia-stellar-usdc-v1".to_owned());
        cfg.rails.funding_source_eoa = "0x9999999999999999999999999999999999999999".to_owned();

        let explicit_signer = "0x1111111111111111111111111111111111111111";
        let beneficiary_g = "GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5";
        let treasury_c = "CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ";
        let quote = Quote {
            capacity: None,
            id: "01900000-0000-7000-8000-000000000199".to_owned(),
            org_id: "01900000-0000-7000-8000-000000000110".to_owned(),
            treasury_id: "01900000-0000-7000-8000-000000000120".to_owned(),
            account_id: "01900000-0000-7000-8000-000000000130".to_owned(),
            route: RouteId::CctpSepoliaStellarUsdcV1,
            asset: SEPOLIA_USDC_ASSET_ID.to_owned(),
            gross: "1000000".to_owned(),
            beneficiary: treasury_c.to_owned(),
            action: Action::Transfer,
            destination_asset: STELLAR_USDC_ASSET_ID.to_owned(),
            fee: "0".to_owned(),
            fee_cap: "10000".to_owned(),
            native_asset: "eip155:11155111/native/ETH".to_owned(),
            native_cap: "100000000000000".to_owned(),
            minimum: "9900000".to_owned(),
            expires_at: "2026-12-18T12:00:00Z".to_owned(),
            snapshot: DEFAULT_EPOCH_HEX.to_owned(),
        };
        let bound = BoundIntent {
            epoch: [1u8; 32],
            org: [2u8; 16],
            treasury: treasury_c.to_owned(),
            network_hash: stellar_testnet_network_hash(),
            version: 1,
            policy_hash: [3u8; 32],
            proposer: explicit_signer.to_owned(),
            grant_id: [0u8; 32],
            route: 2,
            chain_id: 11_155_111,
            source_asset: quote.asset.clone(),
            destination_asset: quote.destination_asset.clone(),
            gross: 1_000_000,
            beneficiary: [0u8; 20],
            action: 0,
            handler: [0u8; 20],
            minimum: 9_900_000,
            fee_cap: 10_000,
            native_cap: 100_000_000_000_000,
            quote_hash: [4u8; 32],
            nonce: [5u8; 32],
            deadline: 1_797_600_000,
        };
        let intent = Intent {
            id: "01900000-0000-7000-8000-000000000189".to_owned(),
            org_id: quote.org_id.clone(),
            treasury_id: quote.treasury_id.clone(),
            quote_id: quote.id.clone(),
            policy_id: "01900000-0000-7000-8000-000000000140".to_owned(),
            proposer_id: "01900000-0000-7000-8000-000000000101".to_owned(),
            nonce: "0x0505050505050505050505050505050505050505050505050505050505050505".to_owned(),
            digest: "0x0606060606060606060606060606060606060606060606060606060606060606".to_owned(),
            deadline: "2026-12-18T12:00:00Z".to_owned(),
            status: Status::Authorized,
            revision: 1,
        };
        let agg = IntentAggregate {
            row_no: 1,
            intent,
            bound,
            assisted_funding: false,
            transitions: Vec::new(),
            approvals: std::collections::BTreeMap::new(),
            reservation: None,
            attempts: Vec::new(),
            chain_txs: Vec::new(),
            provider_message: None,
            receipt: None,
            dest_actions: Vec::new(),
            recovery_claims: Vec::new(),
            funded_at_secs: None,
            action_failed: false,
            last_action_attempt: 0,
            proposer_auth: None,
        };
        let t_row = TreasuryRow {
            row_no: 1,
            treasury: orbitra_rail_common::Treasury {
                id: quote.treasury_id.clone(),
                org_id: quote.org_id.clone(),
                name: "Test".to_owned(),
                contract: treasury_c.to_owned(),
                epoch: DEFAULT_EPOCH_HEX.to_owned(),
                paused: false,
                created_at: "2026-12-17T00:00:00Z".to_owned(),
            },
            admins: vec![beneficiary_g.to_owned()],
            operators: vec![beneficiary_g.to_owned()],
            spend_suppressed: false,
            lifetime_dispatched_by_asset: std::collections::BTreeMap::new(),
            daily_used_by_asset_day: std::collections::BTreeMap::new(),
        };
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("rt");

        cfg.rails.sepolia_rpc_url = spawn_http_mock(&format!(
            r#"{{"jsonrpc":"2.0","id":1,"result":"0x{:064x}"}}"#,
            0u64
        ));
        let (approve_prep, _) = rt
            .block_on(prepare_dispatch_payload(
                &cfg,
                &agg,
                &quote,
                [4u8; 32],
                &t_row,
                explicit_signer,
                "01900000-0000-7000-8000-000000000198",
                1_797_500_000,
                "2026-12-18T00:10:00Z",
                "tr-cctp-approve",
            ))
            .expect("approve phase")
            .expect("returns approve payload");
        assert_eq!(approve_prep.phase, Phase::Approve);
        assert_eq!(approve_prep.signer, explicit_signer);
        let raw_approve = base64_decode(&approve_prep.unsigned).expect("valid b64");
        let parsed_approve: serde_json::Value = serde_json::from_slice(&raw_approve).expect("json");
        assert_eq!(parsed_approve["signer"], explicit_signer);
        assert_eq!(parsed_approve["method"], "approve");
        assert!(parsed_approve["to"]
            .as_str()
            .is_some_and(|v| v.eq_ignore_ascii_case("0x1c7d4b196cb0c7b01d743fbc6116a902379c7238")));
        assert!(parsed_approve["data"]
            .as_str()
            .is_some_and(|d| d.starts_with("0x095ea7b3")));

        cfg.rails.sepolia_rpc_url = spawn_http_mock(&format!(
            r#"{{"jsonrpc":"2.0","id":1,"result":"0x{:064x}"}}"#,
            1_000_000u64
        ));
        let (dispatch_prep, _) = rt
            .block_on(prepare_dispatch_payload(
                &cfg,
                &agg,
                &quote,
                [4u8; 32],
                &t_row,
                explicit_signer,
                "01900000-0000-7000-8000-000000000197",
                1_797_500_000,
                "2026-12-18T00:10:00Z",
                "tr-cctp-dispatch",
            ))
            .expect("dispatch phase")
            .expect("returns deposit payload");
        assert_eq!(dispatch_prep.phase, Phase::Dispatch);
        assert_eq!(dispatch_prep.signer, explicit_signer);
        let raw_dispatch = base64_decode(&dispatch_prep.unsigned).expect("valid b64");
        let parsed_dispatch: serde_json::Value =
            serde_json::from_slice(&raw_dispatch).expect("json");
        assert_eq!(parsed_dispatch["signer"], explicit_signer);
        assert_eq!(parsed_dispatch["method"], "depositForBurnWithHook");
        assert_eq!(parsed_dispatch["to"], SEPOLIA_MESSENGER);
    }

    const AUTH_ADMIN: &str = "GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5";
    const AUTH_CONTRACT: &str = "CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ";

    /// Loopback Soroban RPC whose simulation returns `auth` verbatim.
    fn mock_rpc_with_auth(auth: &[String]) -> String {
        mock_rpc_with_fee("1", auth)
    }

    fn mock_rpc_with_fee(min_fee: &'static str, auth: &[String]) -> String {
        use stellar_xdr::curr::*;
        let entry = LedgerEntryData::Account(AccountEntry {
            account_id: AccountId(PublicKey::PublicKeyTypeEd25519(Uint256([0; 32]))),
            balance: 1,
            seq_num: SequenceNumber(1),
            num_sub_entries: 0,
            inflation_dest: None,
            flags: 0,
            home_domain: Default::default(),
            thresholds: Thresholds([1, 0, 0, 0]),
            signers: Default::default(),
            ext: AccountEntryExt::V0,
        })
        .to_xdr_base64(Limits::none())
        .unwrap();
        let data = SorobanTransactionData {
            ext: SorobanTransactionDataExt::V0,
            resources: SorobanResources {
                footprint: Default::default(),
                instructions: 1,
                disk_read_bytes: 1,
                write_bytes: 1,
            },
            resource_fee: 1,
        }
        .to_xdr_base64(Limits::none())
        .unwrap();
        let auth = serde_json::to_string(auth).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock rpc");
        let url = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().expect("accept");
                let mut buf = vec![0u8; 16384];
                let n = stream.read(&mut buf).expect("read");
                let body = if String::from_utf8_lossy(&buf[..n]).contains("getLedgerEntries") {
                    format!(r#"{{"result":{{"entries":[{{"xdr":"{entry}"}}]}}}}"#)
                } else {
                    format!(
                        r#"{{"result":{{"minResourceFee":"{min_fee}","transactionData":"{data}","results":[{{"auth":{auth}}}]}}}}"#
                    )
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(resp.as_bytes()).expect("write");
            }
        });
        url
    }

    fn call_of(
        contract: &str,
        function: &str,
        args: Vec<stellar_xdr::curr::ScVal>,
        subs: Vec<stellar_xdr::curr::SorobanAuthorizedInvocation>,
    ) -> stellar_xdr::curr::SorobanAuthorizedInvocation {
        use stellar_xdr::curr::*;
        SorobanAuthorizedInvocation {
            function: SorobanAuthorizedFunction::ContractFn(InvokeContractArgs {
                contract_address: strkey_to_sc_address(contract).unwrap(),
                function_name: ScSymbol(function.try_into().unwrap()),
                args: args.try_into().unwrap(),
            }),
            sub_invocations: subs.try_into().unwrap(),
        }
    }

    fn source_entry(root: stellar_xdr::curr::SorobanAuthorizedInvocation) -> String {
        use stellar_xdr::curr::*;
        SorobanAuthorizationEntry {
            credentials: SorobanCredentials::SourceAccount,
            root_invocation: root,
        }
        .to_xdr_base64(Limits::none())
        .unwrap()
    }

    #[tokio::test]
    async fn rpc_auth_entries_must_match_the_requested_call() {
        use stellar_xdr::curr::*;
        let arg = ScVal::U32(1);
        let args = [ScVal::U32(1).to_xdr(Limits::none()).unwrap()];
        let good = call_of(AUTH_CONTRACT, "reserve", vec![arg.clone()], vec![]);
        let drain = call_of(
            DEFAULT_AXELAR_ITS_STELLAR,
            "transfer",
            vec![arg.clone()],
            vec![],
        );
        let foreign = SorobanAuthorizationEntry {
            credentials: SorobanCredentials::Address(SorobanAddressCredentials {
                address: strkey_to_sc_address(AUTH_ADMIN).unwrap(),
                nonce: 1.into(),
                signature_expiration_ledger: 100,
                signature: ScVal::Void,
            }),
            root_invocation: good.clone(),
        }
        .to_xdr_base64(Limits::none())
        .unwrap();
        let bad: Vec<(&str, Vec<String>)> = vec![
            (
                "contract",
                vec![source_entry(call_of(
                    DEFAULT_AXELAR_ITS_STELLAR,
                    "reserve",
                    vec![arg.clone()],
                    vec![],
                ))],
            ),
            (
                "function",
                vec![source_entry(call_of(
                    AUTH_CONTRACT,
                    "upgrade",
                    vec![arg.clone()],
                    vec![],
                ))],
            ),
            (
                "args",
                vec![source_entry(call_of(
                    AUTH_CONTRACT,
                    "reserve",
                    vec![ScVal::U32(2)],
                    vec![],
                ))],
            ),
            (
                "sub-invocation",
                vec![source_entry(call_of(
                    AUTH_CONTRACT,
                    "reserve",
                    vec![arg.clone()],
                    vec![drain],
                ))],
            ),
            ("address credentials", vec![foreign]),
            (
                "extra entry",
                vec![source_entry(good.clone()), source_entry(good.clone())],
            ),
            ("garbage", vec!["AAAA".to_owned()]),
        ];
        for (case, auth) in bad {
            let url = mock_rpc_with_auth(&auth);
            let xdr =
                try_prepare_soroban_invoke_xdr(&url, AUTH_ADMIN, AUTH_CONTRACT, "reserve", &args)
                    .await;
            assert!(xdr.is_none(), "accepted wrong {case}");
        }
        let url = mock_rpc_with_auth(&[source_entry(good)]);
        assert!(
            try_prepare_soroban_invoke_xdr(&url, AUTH_ADMIN, AUTH_CONTRACT, "reserve", &args)
                .await
                .is_some()
        );

        let url = mock_rpc_with_auth(&[source_entry(call_of(
            AUTH_CONTRACT,
            "transfer",
            vec![arg],
            vec![],
        ))]);
        let created = try_prepare_create_treasury_xdr(
            &url,
            AUTH_ADMIN,
            [1; 32],
            [2; 32],
            &[AUTH_ADMIN.to_owned()],
            &[AUTH_ADMIN.to_owned()],
            [3; 32],
            &[AUTH_CONTRACT.to_owned()],
        )
        .await;
        assert!(
            created.is_none(),
            "create treasury accepted a foreign authorization"
        );
    }

    #[tokio::test]
    async fn simulated_fee_above_ceiling_is_refused() {
        use stellar_xdr::curr::ScVal;
        let args = [ScVal::U32(1).to_xdr(Limits::none()).unwrap()];
        let good = source_entry(call_of(
            AUTH_CONTRACT,
            "reserve",
            vec![ScVal::U32(1)],
            vec![],
        ));
        // Default ceiling is 50_000_000 stroops, inclusion fee of 100 included.
        for (min_fee, ok) in [
            ("49999900", true),
            ("49999901", false),
            ("18446744073709551615", false),
        ] {
            let url = mock_rpc_with_fee(min_fee, std::slice::from_ref(&good));
            let xdr =
                try_prepare_soroban_invoke_xdr(&url, AUTH_ADMIN, AUTH_CONTRACT, "reserve", &args)
                    .await;
            assert_eq!(xdr.is_some(), ok, "invoke with {min_fee}");
        }
        for (min_fee, ok) in [("1", true), ("1000000000", false)] {
            let url = mock_rpc_with_fee(min_fee, &[]);
            let created = try_prepare_create_treasury_xdr(
                &url,
                AUTH_ADMIN,
                [1; 32],
                [2; 32],
                &[AUTH_ADMIN.to_owned()],
                &[AUTH_ADMIN.to_owned()],
                [3; 32],
                &[AUTH_CONTRACT.to_owned()],
            )
            .await;
            assert_eq!(created.is_some(), ok, "create treasury with {min_fee}");
        }
    }

    #[test]
    fn fee_ceiling_env_value_fails_closed() {
        assert_eq!(parse_fee_ceiling(None), 50_000_000);
        assert_eq!(parse_fee_ceiling(Some(" ")), 50_000_000);
        assert_eq!(parse_fee_ceiling(Some("2000")), 2_000);
        assert_eq!(parse_fee_ceiling(Some("5 XLM")), 0);
        assert_eq!(parse_fee_ceiling(Some("-1")), 0);
    }

    #[test]
    fn dispatch_accepts_only_the_rail_fee_below_the_root() {
        use stellar_xdr::curr::*;
        let rails: Vec<String> = (1..=3u8)
            .map(|n| stellar_strkey::Contract([n; 32]).to_string())
            .collect();
        let bound = BoundIntent {
            epoch: [1; 32],
            org: [2; 16],
            treasury: AUTH_CONTRACT.to_owned(),
            network_hash: stellar_testnet_network_hash(),
            version: 1,
            policy_hash: [3; 32],
            proposer: AUTH_ADMIN.to_owned(),
            grant_id: [0; 32],
            route: 3,
            chain_id: 11_155_111,
            source_asset: STELLAR_USDC_ASSET_ID.to_owned(),
            destination_asset: SEPOLIA_USDC_ASSET_ID.to_owned(),
            gross: 10_000_000,
            beneficiary: [0x12; 20],
            action: 1,
            handler: [0; 20],
            minimum: 9_900_000,
            fee_cap: 100_000,
            native_cap: 500,
            quote_hash: [4; 32],
            nonce: [5; 32],
            deadline: 1_797_600_000,
        };
        for (route, index, function, to) in [
            (3, 1, "send_oft", DEFAULT_LZ_ENDPOINT_STELLAR),
            (4, 2, "send_its", rails[2].as_str()),
        ] {
            let mut bound = bound.clone();
            bound.route = route;
            let fee = dispatch_operator_fee(
                AUTH_ADMIN,
                AUTH_CONTRACT,
                &bound,
                &rails,
                DEFAULT_LZ_ENDPOINT_STELLAR,
            )
            .expect("fee");
            let address = |a: &str| ScVal::Address(strkey_to_sc_address(a).unwrap());
            let tree = |rail: &str, to: &str, amount: u64| {
                let amount = ScVal::I128(Int128Parts { hi: 0, lo: amount });
                let transfer = call_of(
                    STELLAR_XLM_SAC,
                    "transfer",
                    vec![address(AUTH_ADMIN), address(to), amount],
                    vec![],
                );
                let args = fee.rail_args.clone();
                vec![call_of(rail, function, args, vec![transfer])]
            };
            let rail = rails[index].as_str();
            assert!(fee.matches(&tree(rail, to, 500)));
            assert_eq!(fee.matches(&tree(rail, to, 499)), route == 3);
            assert!(!fee.matches(&tree(rail, to, 501)));
            assert!(!fee.matches(&tree(rail, AUTH_CONTRACT, 500)));
            assert!(!fee.matches(&tree(&rails[0], to, 500)));
            assert!(!fee.matches(&[]));
        }
        assert!(dispatch_operator_fee(AUTH_ADMIN, AUTH_CONTRACT, &bound, &[], "").is_none());
    }

    #[test]
    fn unprobeable_enabled_route_is_never_reported_available() {
        let mut cfg = BackendConfig::default();
        cfg.rails.mode = "TESTNET".to_owned();
        cfg.rails.live_probe_routes = true;
        cfg.rails.soroban_rpc_url = "not-a-url".to_owned();
        cfg.rails.sepolia_rpc_url = "not-a-url".to_owned();
        cfg.rails.iris_base_url = "not-a-url".to_owned();
        cfg.rails.lz_scan_base_url = "not-a-url".to_owned();
        cfg.rails.axelarscan_base_url = "not-a-url".to_owned();
        for route in [
            "cctp-stellar-sepolia-usdc-v1",
            "oft-stellar-sepolia-orblz-v1",
            "its-stellar-sepolia-orbax-v1",
        ] {
            cfg.rails.routes_enabled.insert(route.to_owned());
        }
        let rt = tokio::runtime::Runtime::new().unwrap();
        let caps = rt.block_on(resolve_route_capabilities(&cfg, "2026-12-18T10:00:00Z"));
        for cap in caps {
            assert!(!cap.available, "{:?} {}", cap.route, cap.reason);
        }
    }

    #[test]
    fn testnet_env_rejects_missing_or_malformed_addresses() {
        let checksummed = "0x9187D2ceF1e74640b5DfDbEC708239B60f9267B3";
        let env = |vault: &'static str, oft: &'static str| {
            move |k: &str| match k {
                "ORBITRA_VAULT_EVM" => Some(vault.to_owned()),
                "ORBITRA_REFERENCE_DEPOSIT_EVM" => Some(checksummed.to_owned()),
                "ORBITRA_LZ_SEPOLIA_OFT" => Some(oft.to_owned()),
                _ => None,
            }
        };
        assert_eq!(
            check_testnet_env(&env("0x9187D2ceF1e74640b5DfDbEC708239B60f9267B3", "")),
            Ok(())
        );
        assert!(env_evm_bytes(checksummed).is_some());
        assert!(check_testnet_env(&env("", "")).is_err());
        assert!(check_testnet_env(&env("0x1234", "")).is_err());
        assert!(
            check_testnet_env(&env("0x9187D2ceF1e74640b5DfDbEC708239B60f9267B3", "nope")).is_err()
        );
    }
}

#[cfg(test)]
mod destination_tests {
    #[tokio::test]
    async fn deposit_payload_executes_attempt_one_on_the_vault() {
        let mut cfg = crate::treasury::BackendConfig::default();
        cfg.rails.vault_evm = [0x55; 20];
        let digest = format!("0x{}", "ab".repeat(32));
        let signer = "0x1111111111111111111111111111111111111111";
        let raw = super::prepare_destination_payload(&cfg, false, &[], &digest, signer)
            .await
            .expect("payload");
        let data = super::encode_vault_execute(&digest, 1).expect("calldata");
        assert_eq!(data.len(), 68);
        assert_eq!(data[67], 1);
        let json =
            String::from_utf8(crate::auth::base64_decode(&raw).unwrap_or(raw.clone().into_bytes()))
                .expect("utf8");
        assert!(json.contains(&format!("0x{}", "55".repeat(20))), "{json}");
        // A mint without a recorded burn has nothing to attest.
        assert!(
            super::prepare_destination_payload(&cfg, true, &[], &digest, signer)
                .await
                .is_none()
        );
    }

    #[test]
    fn vault_last_attempt_is_the_fifth_claims_word() {
        let word = |n: u64| format!("{n:064x}");
        let claim = format!(
            "0x{}{}{}{}{}{}",
            word(9),
            word(9),
            word(9),
            word(9),
            word(2),
            word(1)
        );
        assert_eq!(super::parse_last_attempt(&claim), Some(2));
        assert_eq!(super::parse_last_attempt("0x"), None);
    }
}
