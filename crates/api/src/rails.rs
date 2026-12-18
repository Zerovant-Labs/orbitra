use crate::auth::{format_utc_rfc3339, ApiError};
use crate::treasury::{
    parse_evm_bytes, BackendConfig, IntentAggregate, TreasuryRow, DEFAULT_REFERENCE_DEPOSIT_EVM,
    ORBAX_ASSET_ID, ORBLZ_DEST_ASSET_ID, ORBLZ_SOURCE_ASSET_ID, SEPOLIA_USDC_ASSET_ID,
    STELLAR_USDC_ASSET_ID,
};
use orbitra_rail_axelar::command::{
    encode_its_hub_transfer_payload, hex_encode_prefixed as axelar_hex_prefixed,
    parse_hex32 as axelar_parse_hex32, AXELAR_STELLAR_CHAIN, ORBAX_DECIMALS,
};
use orbitra_rail_axelar::observe::compute_command_id as axelar_command_id;
use orbitra_rail_axelar::rpc::{AxelarRpcConfig, LiveItsRail, DEFAULT_AXELARSCAN_TESTNET_URL};
use orbitra_rail_axelar::{ItsPrepareFixtureParams, ItsRail};
use orbitra_rail_cctp::message::{
    base64_encode as cctp_b64, hex_encode_prefixed as cctp_hex_prefixed, parse_evm_address_hex,
    stellar_testnet_network_hash, SEPOLIA_DOMAIN, SEPOLIA_MESSENGER,
    STANDARD_MIN_FINALITY_THRESHOLD, STELLAR_FORWARDER, STELLAR_MESSENGER, STELLAR_TESTNET_DOMAIN,
    STELLAR_USDC_SAC,
};
use orbitra_rail_cctp::prepare::{
    prepare_burn, prepare_funding, OutboundBurnConfig, PrepareFundingParams,
};
use orbitra_rail_cctp::rpc::{
    CctpRpcConfig, LiveCircleRail, DEFAULT_IRIS_SANDBOX_URL, DEFAULT_SOROBAN_TESTNET_RPC,
};
use orbitra_rail_common::{
    Action, EvidenceLevel, NetworkId, Phase, Prepared, Quote, QuoteRequest, RailV1,
    RouteCapability, RouteId,
};
use orbitra_rail_layerzero::packet::{
    hex_encode_prefixed as lz_hex_prefixed, OftMessagingFee, OftRouteConfig,
};
use orbitra_rail_layerzero::rpc::{LayerZeroRpcConfig, LiveOftRail, DEFAULT_LZ_SCAN_SANDBOX_URL};
use orbitra_rail_layerzero::OftRail;
use std::collections::BTreeSet;
use std::time::Duration;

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
    pub funding_source_eoa: String,
    pub live_probe_routes: bool,
    pub live_verified_routes: BTreeSet<String>,
}

impl Default for ApiRailConfig {
    fn default() -> Self {
        let mut vault_evm = DEFAULT_LOCAL_VAULT_EVM;
        if let Ok(raw) = std::env::var("ORBITRA_VAULT_EVM") {
            if let Some(parsed) = parse_evm_bytes(raw.trim()) {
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
            .and_then(|v| parse_evm_bytes(v.trim()))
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
            funding_source_eoa,
            live_probe_routes,
            live_verified_routes,
        }
    }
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

fn build_cctp_client(cfg: &BackendConfig) -> Result<LiveCircleRail, String> {
    let ref_dep = parse_evm_address_hex(&cfg.reference_deposit_evm).unwrap_or_else(|_| {
        parse_evm_address_hex(DEFAULT_REFERENCE_DEPOSIT_EVM).unwrap_or([0x34; 20])
    });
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
        for cap in static_route_capabilities(cfg, checked_at) {
            let key = route_id_str(&cap.route);
            if cfg.rails.routes_enabled.contains(key) {
                if let Some(mut live) = by_route.remove(key) {
                    if cfg.rails.live_verified_routes.contains(key) && live.available {
                        live.evidence = EvidenceLevel::LiveVerified;
                    }
                    out.push(live);
                    continue;
                }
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

    match quote.route {
        RouteId::CctpStellarSepoliaUsdcV1 => {
            let ref_dep = parse_evm_bytes(&cfg.reference_deposit_evm).unwrap_or([0u8; 20]);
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
            match prepare_burn(&normalized_bound, &burn_cfg, now_secs) {
                Ok(mut bundle) => {
                    bundle.prepared.digest = agg.intent.digest.clone();
                    let unsigned_b64 = bundle.prepared.unsigned.clone();
                    Ok(Some((bundle.prepared, unsigned_b64)))
                }
                Err(_) if strict_live => Err(ApiError::dependency_unavailable(trace_id)),
                Err(_) => Ok(None),
            }
        }
        RouteId::CctpSepoliaStellarUsdcV1 => {
            let source_eoa = if cfg.rails.funding_source_eoa.is_empty() {
                signer.to_owned()
            } else {
                cfg.rails.funding_source_eoa.clone()
            };
            let params = PrepareFundingParams {
                preparation_id: prep_id.to_owned(),
                allowance_preparation_id: format!("allow-{prep_id}"),
                epoch: normalized_bound.epoch,
                org: normalized_bound.org,
                source_eoa,
                nonce: normalized_bound.nonce,
                current_allowance: u64::try_from(normalized_bound.gross).unwrap_or(0),
                sepolia_messenger: SEPOLIA_MESSENGER.to_owned(),
                stellar_forwarder: STELLAR_FORWARDER.to_owned(),
                min_finality_threshold: STANDARD_MIN_FINALITY_THRESHOLD,
                now_unix: now_secs,
                expires_at: expires_at.to_owned(),
            };
            let _ = quote_hash;
            match prepare_funding(quote, &params) {
                Ok(mut bundle) => {
                    bundle.deposit_prepared.digest = agg.intent.digest.clone();
                    let unsigned_b64 = bundle.deposit_prepared.unsigned.clone();
                    Ok(Some((bundle.deposit_prepared, unsigned_b64)))
                }
                Err(_) if strict_live => Err(ApiError::dependency_unavailable(trace_id)),
                Err(_) => Ok(None),
            }
        }
        RouteId::OftStellarSepoliaOrblzV1 => {
            if normalized_bound.fee_cap == 0
                && normalized_bound.gross % 10 == 0
                && normalized_bound.minimum == normalized_bound.gross
            {
                normalized_bound.minimum /= 10;
            }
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
            let quoted_fee = if strict_live {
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
                        return Ok(Some((prepared, unsigned_b64)));
                    }
                    Err(_) => return Err(ApiError::dependency_unavailable(trace_id)),
                }
            } else {
                normalized_bound.native_cap
            };
            let fee = OftMessagingFee {
                native_fee: quoted_fee,
                zro_fee: 0,
            };
            let nonce_seq =
                u64::from_be_bytes(normalized_bound.nonce[..8].try_into().unwrap_or([0; 8])).max(1);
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
            } else if strict_live {
                Err(ApiError::dependency_unavailable(trace_id))
            } else {
                Ok(None)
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
                    .prepare(normalized_bound)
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
                return Ok(Some((prepared, unsigned_b64)));
            }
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
    fn testnet_routes_and_live_quote_and_burn_preparation_work_end_to_end() {
        let iris_url = spawn_http_mock(r#"[{"minimumFee":2500}]"#);
        let mut cfg = BackendConfig::default();
        cfg.rails.mode = "TESTNET".to_owned();
        cfg.rails
            .routes_enabled
            .insert("cctp-stellar-sepolia-usdc-v1".to_owned());
        cfg.rails.iris_base_url = iris_url;
        cfg.rails.vault_evm = [0x22; 20];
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

        let agg = IntentAggregate {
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
        };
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
        let (prepared, _) = rt
            .block_on(prepare_dispatch_payload(
                &cfg,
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
    }
}
