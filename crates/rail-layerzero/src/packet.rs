use std::fmt;

pub const ROUTE_OFT_OUTBOUND: u32 = 3;
pub const STELLAR_TESTNET_EID: u32 = 40_600;
pub const SEPOLIA_EID: u32 = 40_161;
pub const SEPOLIA_CHAIN_ID: u64 = 11_155_111;

pub const STELLAR_TESTNET_PASSPHRASE: &str = "Test SDF Network ; September 2015";
pub const ORBLZ_SOURCE_ASSET_ID: &str = "runtime:ORBLZ:SAC";
pub const ORBLZ_DESTINATION_ASSET_ID: &str = "runtime:ORBLZ:OFT";
pub const STELLAR_NATIVE_ASSET_ID: &str = "stellar:testnet/native/XLM";

pub const STELLAR_DECIMALS: u32 = 7;
pub const SHARED_DECIMALS: u32 = 6;
pub const EVM_DECIMALS: u32 = 6;
pub const DECIMAL_CONVERSION_RATE: i128 = 10;

pub const OUTBOUND_MIN_ATOMIC_STELLAR: i128 = 10;
pub const OUTBOUND_MAX_ATOMIC_STELLAR: i128 = 10_000_000;

pub const STELLAR_ENDPOINT: &str = "CALTBA5S6GRJEHAXFP45LGGLKWWAF7HTZCPNUBUJF2HWWRRLQNV35AIV";
pub const STELLAR_SEND_LIBRARY: &str = "CCMLPCAWCPIIMXOHJJKU3NZLOFTT2O6QTB2UUFPN6SEHLK35QRHVKKMB";
pub const STELLAR_RECEIVE_LIBRARY: &str =
    "CCMLPCAWCPIIMXOHJJKU3NZLOFTT2O6QTB2UUFPN6SEHLK35QRHVKKMB";
pub const STELLAR_EXECUTOR: &str = "CCAVZ7ESAV3PDJ6PISRCXVZCXFFH4NGI7K7MVMZZDR33LC5AD3UPZATT";
pub const STELLAR_LZ_LABS_DVN: &str = "CB7EWGPRGD3R3CD2DIYIVXMOEFDINVBGBFFQLFMEMXFWJFJIMHA7ZLSA";
pub const STELLAR_MAX_MESSAGE_BYTES: usize = 10_000;
pub const STELLAR_SEND_CONFIRMATIONS: u64 = 1;
pub const STELLAR_RECEIVE_CONFIRMATIONS: u64 = 2;

pub const SEPOLIA_ENDPOINT: &str = "0x6edce65403992e310a62460808c4b910d972f10f";
pub const SEPOLIA_SEND_LIBRARY: &str = "0xcc1ae8cf5d3904cef3360a9532b477529b177cce";
pub const SEPOLIA_RECEIVE_LIBRARY: &str = "0xdaf00f5ee2158dd58e0d3857851c432e34a3a851";
pub const SEPOLIA_EXECUTOR: &str = "0x718b92b5cb0a5552039b593faf724d182a881eda";
pub const SEPOLIA_LZ_LABS_DVN: &str = "0x8eebf8b423b73bfca51a1db4b7354aa0bfca9193";
pub const SEPOLIA_SEND_CONFIRMATIONS: u64 = 2;
pub const SEPOLIA_RECEIVE_CONFIRMATIONS: u64 = 1;

pub const PACKET_VERSION_V1: u8 = 1;
pub const PACKET_HEADER_LEN: usize = 81;
pub const GUID_LEN: usize = 32;
pub const OFT_MSG_BASE_LEN: usize = 40;
pub const OFT_PACKET_LEN: usize = PACKET_HEADER_LEN + GUID_LEN + OFT_MSG_BASE_LEN;

pub const LZ_OPTIONS_TYPE_3: u16 = 3;
pub const EXECUTOR_WORKER_ID: u8 = 1;
pub const OPTION_TYPE_LZRECEIVE: u8 = 1;
pub const DEFAULT_LZRECEIVE_GAS: u128 = 800_000;
pub const DEFAULT_LZRECEIVE_VALUE: u128 = 0;
pub const ORBITRA_LZRECEIVE_OPTIONS_LEN: usize = 22;

pub const DEFAULT_STELLAR_QUOTE_STROOPS: i128 = 1_822_937;

const ZERO_STELLAR_CONTRACT: &str = "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4";
const ZERO_EVM_ADDRESS: &str = "0x0000000000000000000000000000000000000000";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StellarAddressKind {
    Account,
    Contract,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum LayerZeroError {
    PacketTooShort {
        actual: usize,
        expected: usize,
    },
    UnsupportedPacketVersion(u8),
    ZeroNonce,
    EidSwap {
        src_eid: u32,
        dst_eid: u32,
    },
    InvalidEid {
        src_eid: u32,
        dst_eid: u32,
    },
    WrongPeer {
        side: &'static str,
        expected: [u8; 32],
        actual: [u8; 32],
    },
    UnknownPeer(&'static str),
    DeadOrEmptyDvn(&'static str),
    DvnConfirmationZero(&'static str),
    FrozenAddressMismatch {
        field: &'static str,
        expected: &'static str,
        actual: String,
    },
    InvalidStrKey(&'static str),
    InvalidAddress(&'static str),
    InvalidGuid {
        expected: [u8; 32],
        actual: [u8; 32],
    },
    NonPositiveAmount,
    SeventhDigitDust(i128),
    SharedAmountOverflow(i128),
    AmountOverflow,
    AmountOutOfRange {
        amount: i128,
        min: i128,
        max: i128,
    },
    InvalidAmountFormat,
    MinAmountMismatch {
        amount_ld: i128,
        min_amount_ld: i128,
    },
    NonZeroTokenFee(i128),
    NonZeroZroFee(i128),
    InvalidNativeFee(&'static str),
    NativeFeeExceedsCap {
        native_fee: i128,
        native_cap: i128,
    },
    NativeFeeBelowQuoted {
        native_fee: i128,
        quoted: i128,
    },
    InvalidOptions(&'static str),
    NonEmptyComposeMsg(usize),
    NonEmptyOftCmd(usize),
    UnsupportedRoute,
    UnsupportedAction,
    UnsupportedAsset,
    WrongChainId(u64),
    NonZeroHandler,
    ExpiredDeadline,
    InvalidHex,
    InvalidRequest(&'static str),
    MessageTooLarge(usize),
}

impl fmt::Display for LayerZeroError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PacketTooShort { actual, expected } => {
                write!(f, "OFT packet shorter than {expected} bytes (got {actual})")
            }
            Self::UnsupportedPacketVersion(v) => {
                write!(f, "unsupported LayerZero packet version {v}")
            }
            Self::ZeroNonce => write!(f, "LayerZero packet nonce must be positive"),
            Self::EidSwap { src_eid, dst_eid } => {
                write!(
                    f,
                    "swapped or reversed LayerZero EIDs: src={src_eid}, dst={dst_eid}"
                )
            }
            Self::InvalidEid { src_eid, dst_eid } => {
                write!(f, "invalid LayerZero EIDs: src={src_eid}, dst={dst_eid}")
            }
            Self::WrongPeer { side, .. } => write!(f, "unexpected {side} OFT peer"),
            Self::UnknownPeer(msg) => write!(f, "unknown OFT peer: {msg}"),
            Self::DeadOrEmptyDvn(msg) => write!(f, "dead, empty, or unverified DVN: {msg}"),
            Self::DvnConfirmationZero(side) => write!(f, "{side} DVN confirmations must be >= 1"),
            Self::FrozenAddressMismatch {
                field,
                expected,
                actual,
            } => write!(
                f,
                "frozen address mismatch for {field}: expected {expected}, got {actual}"
            ),
            Self::InvalidStrKey(msg) => write!(f, "invalid Stellar StrKey: {msg}"),
            Self::InvalidAddress(msg) => write!(f, "invalid address: {msg}"),
            Self::InvalidGuid { .. } => write!(f, "LayerZero packet GUID does not match preimage"),
            Self::NonPositiveAmount => write!(f, "amount must be strictly positive"),
            Self::SeventhDigitDust(v) => write!(f, "seventh-digit dust rejected for amount {v}"),
            Self::SharedAmountOverflow(v) => {
                write!(f, "shared 6-decimal amount {v} exceeds u64::MAX")
            }
            Self::AmountOverflow => write!(f, "amount arithmetic overflow"),
            Self::AmountOutOfRange { amount, min, max } => {
                write!(
                    f,
                    "amount {amount} outside allowed route range [{min}, {max}]"
                )
            }
            Self::InvalidAmountFormat => write!(f, "invalid canonical atomic amount string"),
            Self::MinAmountMismatch {
                amount_ld,
                min_amount_ld,
            } => write!(
                f,
                "min_amount_ld ({min_amount_ld}) must equal amount_ld ({amount_ld})"
            ),
            Self::NonZeroTokenFee(fee) => {
                write!(f, "OFT route requires zero token fee (got {fee})")
            }
            Self::NonZeroZroFee(fee) => write!(f, "ZRO fee must be zero (got {fee})"),
            Self::InvalidNativeFee(msg) => write!(f, "invalid native fee: {msg}"),
            Self::NativeFeeExceedsCap {
                native_fee,
                native_cap,
            } => write!(
                f,
                "native fee {native_fee} exceeds signed native cap {native_cap}"
            ),
            Self::NativeFeeBelowQuoted { native_fee, quoted } => {
                write!(f, "native fee {native_fee} is below quoted fee {quoted}")
            }
            Self::InvalidOptions(msg) => write!(f, "invalid Type 3 options: {msg}"),
            Self::NonEmptyComposeMsg(len) => {
                write!(f, "compose_msg must be empty (got {len} bytes)")
            }
            Self::NonEmptyOftCmd(len) => write!(f, "oft_cmd must be empty (got {len} bytes)"),
            Self::UnsupportedRoute => write!(f, "unsupported LayerZero route"),
            Self::UnsupportedAction => write!(f, "OFT route supports TRANSFER action only"),
            Self::UnsupportedAsset => write!(f, "unsupported asset for OFT route"),
            Self::WrongChainId(id) => write!(f, "unexpected destination chainId {id}"),
            Self::NonZeroHandler => write!(f, "TRANSFER action requires zero handler"),
            Self::ExpiredDeadline => write!(f, "intent deadline expired"),
            Self::InvalidHex => write!(f, "invalid hex encoding"),
            Self::InvalidRequest(msg) => write!(f, "invalid request: {msg}"),
            Self::MessageTooLarge(len) => {
                write!(
                    f,
                    "OFT message length {len} exceeds {STELLAR_MAX_MESSAGE_BYTES} bytes"
                )
            }
        }
    }
}

impl std::error::Error for LayerZeroError {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LzReceiveOption {
    pub gas: u128,
    pub value: u128,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DvnConfig {
    pub stellar_required_dvns: Vec<String>,
    pub sepolia_required_dvns: Vec<String>,
    pub stellar_optional_dvns: Vec<String>,
    pub sepolia_optional_dvns: Vec<String>,
    pub optional_threshold: u8,
    pub stellar_send_confirmations: u64,
    pub sepolia_receive_confirmations: u64,
}

impl Default for DvnConfig {
    fn default() -> Self {
        Self {
            stellar_required_dvns: vec![STELLAR_LZ_LABS_DVN.to_string()],
            sepolia_required_dvns: vec![SEPOLIA_LZ_LABS_DVN.to_string()],
            stellar_optional_dvns: Vec::new(),
            sepolia_optional_dvns: Vec::new(),
            optional_threshold: 0,
            stellar_send_confirmations: STELLAR_SEND_CONFIRMATIONS,
            sepolia_receive_confirmations: SEPOLIA_RECEIVE_CONFIRMATIONS,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OftRouteConfig {
    pub src_eid: u32,
    pub dst_eid: u32,
    pub stellar_endpoint: String,
    pub stellar_send_library: String,
    pub stellar_receive_library: String,
    pub stellar_executor: String,
    pub sepolia_endpoint: String,
    pub sepolia_send_library: String,
    pub sepolia_receive_library: String,
    pub sepolia_executor: String,
    pub stellar_peer: String,
    pub sepolia_peer: String,
    pub dvn: DvnConfig,
}

impl OftRouteConfig {
    pub fn default_frozen_for_peers(stellar_peer: &str, sepolia_peer: &str) -> Self {
        Self {
            src_eid: STELLAR_TESTNET_EID,
            dst_eid: SEPOLIA_EID,
            stellar_endpoint: STELLAR_ENDPOINT.to_string(),
            stellar_send_library: STELLAR_SEND_LIBRARY.to_string(),
            stellar_receive_library: STELLAR_RECEIVE_LIBRARY.to_string(),
            stellar_executor: STELLAR_EXECUTOR.to_string(),
            sepolia_endpoint: SEPOLIA_ENDPOINT.to_string(),
            sepolia_send_library: SEPOLIA_SEND_LIBRARY.to_string(),
            sepolia_receive_library: SEPOLIA_RECEIVE_LIBRARY.to_string(),
            sepolia_executor: SEPOLIA_EXECUTOR.to_string(),
            stellar_peer: stellar_peer.to_string(),
            sepolia_peer: sepolia_peer.to_string(),
            dvn: DvnConfig::default(),
        }
    }

    pub fn validate(&self) -> Result<ValidatedOftWiring, LayerZeroError> {
        validate_eid_direction(self.src_eid, self.dst_eid)?;

        check_frozen_field("stellar_endpoint", STELLAR_ENDPOINT, &self.stellar_endpoint)?;
        check_frozen_field(
            "stellar_send_library",
            STELLAR_SEND_LIBRARY,
            &self.stellar_send_library,
        )?;
        check_frozen_field(
            "stellar_receive_library",
            STELLAR_RECEIVE_LIBRARY,
            &self.stellar_receive_library,
        )?;
        check_frozen_field("stellar_executor", STELLAR_EXECUTOR, &self.stellar_executor)?;
        check_frozen_field("sepolia_endpoint", SEPOLIA_ENDPOINT, &self.sepolia_endpoint)?;
        check_frozen_field(
            "sepolia_send_library",
            SEPOLIA_SEND_LIBRARY,
            &self.sepolia_send_library,
        )?;
        check_frozen_field(
            "sepolia_receive_library",
            SEPOLIA_RECEIVE_LIBRARY,
            &self.sepolia_receive_library,
        )?;
        check_frozen_field("sepolia_executor", SEPOLIA_EXECUTOR, &self.sepolia_executor)?;

        let _ = decode_stellar_strkey(STELLAR_ENDPOINT, Some(StellarAddressKind::Contract))?;
        let _ = decode_stellar_strkey(STELLAR_SEND_LIBRARY, Some(StellarAddressKind::Contract))?;
        let _ = decode_stellar_strkey(STELLAR_EXECUTOR, Some(StellarAddressKind::Contract))?;
        let _ = decode_stellar_strkey(STELLAR_LZ_LABS_DVN, Some(StellarAddressKind::Contract))?;

        let _ = parse_evm_address(SEPOLIA_ENDPOINT)?;
        let _ = parse_evm_address(SEPOLIA_SEND_LIBRARY)?;
        let _ = parse_evm_address(SEPOLIA_RECEIVE_LIBRARY)?;
        let _ = parse_evm_address(SEPOLIA_EXECUTOR)?;
        let _ = parse_evm_address(SEPOLIA_LZ_LABS_DVN)?;

        if self.stellar_peer == ZERO_STELLAR_CONTRACT
            || self.stellar_peer == STELLAR_ENDPOINT
            || self.stellar_peer == STELLAR_SEND_LIBRARY
            || self.stellar_peer == STELLAR_EXECUTOR
            || self.stellar_peer == STELLAR_LZ_LABS_DVN
        {
            return Err(LayerZeroError::UnknownPeer(
                "stellar_peer cannot be zero or a protocol infrastructure contract",
            ));
        }
        let stellar_peer_raw =
            decode_stellar_strkey(&self.stellar_peer, Some(StellarAddressKind::Contract))?;
        if stellar_peer_raw == [0u8; 32] {
            return Err(LayerZeroError::UnknownPeer(
                "stellar_peer cannot be all zeros",
            ));
        }

        if self.sepolia_peer == ZERO_EVM_ADDRESS
            || self.sepolia_peer == SEPOLIA_ENDPOINT
            || self.sepolia_peer == SEPOLIA_SEND_LIBRARY
            || self.sepolia_peer == SEPOLIA_RECEIVE_LIBRARY
            || self.sepolia_peer == SEPOLIA_EXECUTOR
            || self.sepolia_peer == SEPOLIA_LZ_LABS_DVN
        {
            return Err(LayerZeroError::UnknownPeer(
                "sepolia_peer cannot be zero or a protocol infrastructure contract",
            ));
        }
        let sepolia_peer_20 = parse_evm_address(&self.sepolia_peer)?;
        if sepolia_peer_20 == [0u8; 20] {
            return Err(LayerZeroError::UnknownPeer(
                "sepolia_peer cannot be all zeros",
            ));
        }
        let sepolia_peer_b32 = evm_address_to_bytes32(&sepolia_peer_20);

        validate_dvn_config(&self.dvn)?;

        Ok(ValidatedOftWiring {
            src_eid: self.src_eid,
            dst_eid: self.dst_eid,
            stellar_peer_raw,
            sepolia_peer_20,
            sepolia_peer_b32,
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ValidatedOftWiring {
    pub src_eid: u32,
    pub dst_eid: u32,
    pub stellar_peer_raw: [u8; 32],
    pub sepolia_peer_20: [u8; 20],
    pub sepolia_peer_b32: [u8; 32],
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OftSendParam {
    pub dst_eid: u32,
    pub to: [u8; 32],
    pub amount_ld: i128,
    pub min_amount_ld: i128,
    pub extra_options: Vec<u8>,
    pub compose_msg: Vec<u8>,
    pub oft_cmd: Vec<u8>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OftMessagingFee {
    pub native_fee: i128,
    pub zro_fee: i128,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OftPacketProof {
    pub version: u8,
    pub nonce: u64,
    pub src_eid: u32,
    pub dst_eid: u32,
    pub sender: [u8; 32],
    pub receiver: [u8; 32],
    pub guid: [u8; 32],
    pub send_to: [u8; 32],
    pub beneficiary: [u8; 20],
    pub amount_sd: u64,
    pub amount_ld: i128,
}

fn check_frozen_field(
    field: &'static str,
    expected: &'static str,
    actual: &str,
) -> Result<(), LayerZeroError> {
    if actual != expected {
        return Err(LayerZeroError::FrozenAddressMismatch {
            field,
            expected,
            actual: actual.to_string(),
        });
    }
    Ok(())
}

/// ORBLZ is a directed Stellar to Sepolia OFT TRANSFER of ORBLZ only: no reverse, USDC, ORBAX or action.
pub fn validate_orblz_request(
    src_eid: u32,
    dst_eid: u32,
    asset: &str,
    action: &str,
) -> Result<(), LayerZeroError> {
    validate_eid_direction(src_eid, dst_eid)?;
    if asset != ORBLZ_SOURCE_ASSET_ID {
        return Err(LayerZeroError::UnsupportedAsset);
    }
    if action != "TRANSFER" {
        return Err(LayerZeroError::UnsupportedAction);
    }
    Ok(())
}

pub fn validate_eid_direction(src_eid: u32, dst_eid: u32) -> Result<(), LayerZeroError> {
    if src_eid == SEPOLIA_EID && dst_eid == STELLAR_TESTNET_EID {
        return Err(LayerZeroError::EidSwap { src_eid, dst_eid });
    }
    if src_eid == dst_eid {
        return Err(LayerZeroError::EidSwap { src_eid, dst_eid });
    }
    if src_eid != STELLAR_TESTNET_EID || dst_eid != SEPOLIA_EID {
        return Err(LayerZeroError::InvalidEid { src_eid, dst_eid });
    }
    Ok(())
}

pub fn validate_dvn_config(dvn: &DvnConfig) -> Result<(), LayerZeroError> {
    if dvn.stellar_send_confirmations == 0 {
        return Err(LayerZeroError::DvnConfirmationZero("stellar"));
    }
    if dvn.sepolia_receive_confirmations == 0 {
        return Err(LayerZeroError::DvnConfirmationZero("sepolia"));
    }
    if dvn.stellar_required_dvns.is_empty() {
        return Err(LayerZeroError::DeadOrEmptyDvn(
            "stellar required DVN set cannot be empty",
        ));
    }
    if dvn.sepolia_required_dvns.is_empty() {
        return Err(LayerZeroError::DeadOrEmptyDvn(
            "sepolia required DVN set cannot be empty",
        ));
    }

    let mut seen_stellar: Vec<[u8; 32]> = Vec::with_capacity(dvn.stellar_required_dvns.len());
    let mut has_pinned_stellar_dvn = false;
    for s in &dvn.stellar_required_dvns {
        if s == ZERO_STELLAR_CONTRACT {
            return Err(LayerZeroError::DeadOrEmptyDvn(
                "stellar required DVN cannot be zero contract",
            ));
        }
        let raw = decode_stellar_strkey(s, Some(StellarAddressKind::Contract))
            .map_err(|_| LayerZeroError::DeadOrEmptyDvn("malformed stellar DVN address"))?;
        if raw == [0u8; 32] {
            return Err(LayerZeroError::DeadOrEmptyDvn(
                "stellar required DVN cannot be all zeros",
            ));
        }
        if seen_stellar.contains(&raw) {
            return Err(LayerZeroError::DeadOrEmptyDvn("duplicate stellar DVN"));
        }
        if s == STELLAR_LZ_LABS_DVN {
            has_pinned_stellar_dvn = true;
        } else {
            return Err(LayerZeroError::DeadOrEmptyDvn(
                "unverified or dead stellar DVN not in active manifest",
            ));
        }
        seen_stellar.push(raw);
    }

    let mut seen_sepolia: Vec<[u8; 20]> = Vec::with_capacity(dvn.sepolia_required_dvns.len());
    let mut has_pinned_sepolia_dvn = false;
    for s in &dvn.sepolia_required_dvns {
        if s == ZERO_EVM_ADDRESS {
            return Err(LayerZeroError::DeadOrEmptyDvn(
                "sepolia required DVN cannot be zero address",
            ));
        }
        let raw = parse_evm_address(s)
            .map_err(|_| LayerZeroError::DeadOrEmptyDvn("malformed sepolia DVN address"))?;
        if raw == [0u8; 20] || is_dead_evm_sentinel(&raw) {
            return Err(LayerZeroError::DeadOrEmptyDvn(
                "sepolia required DVN is zero or dead sentinel",
            ));
        }
        if seen_sepolia.contains(&raw) {
            return Err(LayerZeroError::DeadOrEmptyDvn("duplicate sepolia DVN"));
        }
        if s == SEPOLIA_LZ_LABS_DVN {
            has_pinned_sepolia_dvn = true;
        } else {
            return Err(LayerZeroError::DeadOrEmptyDvn(
                "unverified or dead sepolia DVN not in active manifest",
            ));
        }
        seen_sepolia.push(raw);
    }

    if !has_pinned_stellar_dvn || !has_pinned_sepolia_dvn {
        return Err(LayerZeroError::DeadOrEmptyDvn(
            "no mutually configured working LayerZero Labs DVN",
        ));
    }

    if !dvn.stellar_optional_dvns.is_empty() || !dvn.sepolia_optional_dvns.is_empty() {
        return Err(LayerZeroError::DeadOrEmptyDvn(
            "optional DVNs are unsupported and must be empty",
        ));
    }
    if dvn.optional_threshold != 0 {
        return Err(LayerZeroError::DeadOrEmptyDvn(
            "optional DVN threshold must be zero",
        ));
    }

    Ok(())
}

fn is_dead_evm_sentinel(addr: &[u8; 20]) -> bool {
    let mut prefix_zero = true;
    for &b in &addr[..18] {
        if b != 0 {
            prefix_zero = false;
            break;
        }
    }
    prefix_zero
        && ((addr[18] == 0xde && addr[19] == 0xad) || (addr[18] == 0x00 && addr[19] <= 0x0f))
}

pub fn ld_to_sd(amount_ld: i128) -> Result<u64, LayerZeroError> {
    if amount_ld <= 0 {
        return Err(LayerZeroError::NonPositiveAmount);
    }
    if amount_ld % DECIMAL_CONVERSION_RATE != 0 {
        return Err(LayerZeroError::SeventhDigitDust(amount_ld));
    }
    let shared = amount_ld / DECIMAL_CONVERSION_RATE;
    u64::try_from(shared).map_err(|_| LayerZeroError::SharedAmountOverflow(shared))
}

pub fn sd_to_ld(amount_sd: u64) -> Result<i128, LayerZeroError> {
    if amount_sd == 0 {
        return Err(LayerZeroError::NonPositiveAmount);
    }
    i128::from(amount_sd)
        .checked_mul(DECIMAL_CONVERSION_RATE)
        .ok_or(LayerZeroError::AmountOverflow)
}

pub fn validate_route_amount(amount_ld: i128) -> Result<u64, LayerZeroError> {
    let amount_sd = ld_to_sd(amount_ld)?;
    if !(OUTBOUND_MIN_ATOMIC_STELLAR..=OUTBOUND_MAX_ATOMIC_STELLAR).contains(&amount_ld) {
        return Err(LayerZeroError::AmountOutOfRange {
            amount: amount_ld,
            min: OUTBOUND_MIN_ATOMIC_STELLAR,
            max: OUTBOUND_MAX_ATOMIC_STELLAR,
        });
    }
    Ok(amount_sd)
}

pub fn encode_type3_lz_receive_options(gas: u128, value: u128) -> Result<Vec<u8>, LayerZeroError> {
    if gas == 0 {
        return Err(LayerZeroError::InvalidOptions("lzReceive gas must be > 0"));
    }
    let option_payload_len: u16 = if value == 0 { 16 } else { 32 };
    let option_size: u16 = 1 + option_payload_len;
    let mut out = Vec::with_capacity(2 + 1 + 2 + usize::from(option_size));
    out.extend_from_slice(&LZ_OPTIONS_TYPE_3.to_be_bytes());
    out.push(EXECUTOR_WORKER_ID);
    out.extend_from_slice(&option_size.to_be_bytes());
    out.push(OPTION_TYPE_LZRECEIVE);
    out.extend_from_slice(&gas.to_be_bytes());
    if value != 0 {
        out.extend_from_slice(&value.to_be_bytes());
    }
    Ok(out)
}

pub fn default_orbitra_lz_receive_options() -> Vec<u8> {
    encode_type3_lz_receive_options(DEFAULT_LZRECEIVE_GAS, DEFAULT_LZRECEIVE_VALUE)
        .expect("default Tallyrail Type 3 lzReceive options must encode")
}

pub fn decode_type3_lz_receive_options(raw: &[u8]) -> Result<LzReceiveOption, LayerZeroError> {
    if raw.len() < 2 + 1 + 2 + 1 + 16 {
        return Err(LayerZeroError::InvalidOptions(
            "Type 3 options buffer truncated",
        ));
    }
    let option_type_hdr = u16::from_be_bytes([raw[0], raw[1]]);
    if option_type_hdr != LZ_OPTIONS_TYPE_3 {
        return Err(LayerZeroError::InvalidOptions(
            "options header must be Type 3 (0x0003)",
        ));
    }
    let worker_id = raw[2];
    if worker_id != EXECUTOR_WORKER_ID {
        return Err(LayerZeroError::InvalidOptions(
            "worker ID must be Executor (1)",
        ));
    }
    let option_size = usize::from(u16::from_be_bytes([raw[3], raw[4]]));
    if option_size != 17 && option_size != 33 {
        return Err(LayerZeroError::InvalidOptions(
            "unsupported lzReceive option size",
        ));
    }
    if raw.len() != 5 + option_size {
        return Err(LayerZeroError::InvalidOptions(
            "trailing bytes or length mismatch in Type 3 options",
        ));
    }
    let sub_type = raw[5];
    if sub_type != OPTION_TYPE_LZRECEIVE {
        return Err(LayerZeroError::InvalidOptions(
            "option type must be lzReceive (1)",
        ));
    }
    let mut gas_buf = [0u8; 16];
    gas_buf.copy_from_slice(&raw[6..22]);
    let gas = u128::from_be_bytes(gas_buf);
    if gas == 0 {
        return Err(LayerZeroError::InvalidOptions("lzReceive gas must be > 0"));
    }
    let value = if option_size == 33 {
        let mut val_buf = [0u8; 16];
        val_buf.copy_from_slice(&raw[22..38]);
        u128::from_be_bytes(val_buf)
    } else {
        0
    };
    Ok(LzReceiveOption { gas, value })
}

pub fn validate_orbitra_lz_receive_options(raw: &[u8]) -> Result<LzReceiveOption, LayerZeroError> {
    if raw.len() != ORBITRA_LZRECEIVE_OPTIONS_LEN {
        return Err(LayerZeroError::InvalidOptions(
            "Tallyrail Type 3 options must be exact 22-byte lzReceive(800000, 0)",
        ));
    }
    let parsed = decode_type3_lz_receive_options(raw)?;
    if parsed.gas != DEFAULT_LZRECEIVE_GAS {
        return Err(LayerZeroError::InvalidOptions(
            "Tallyrail Type 3 lzReceive gas must equal 800000",
        ));
    }
    if parsed.value != DEFAULT_LZRECEIVE_VALUE {
        return Err(LayerZeroError::InvalidOptions(
            "Tallyrail Type 3 lzReceive value must equal 0",
        ));
    }
    Ok(parsed)
}

pub fn compute_native_fee_cap(
    quoted_native_fee: i128,
    policy_native_cap: i128,
) -> Result<i128, LayerZeroError> {
    if quoted_native_fee <= 0 {
        return Err(LayerZeroError::InvalidNativeFee(
            "quoted native fee must be positive",
        ));
    }
    if policy_native_cap < quoted_native_fee {
        return Err(LayerZeroError::NativeFeeBelowQuoted {
            native_fee: policy_native_cap,
            quoted: quoted_native_fee,
        });
    }
    let q_u128 = u128::try_from(quoted_native_fee).map_err(|_| LayerZeroError::AmountOverflow)?;
    let num = q_u128
        .checked_mul(120)
        .and_then(|v| v.checked_add(99))
        .ok_or(LayerZeroError::AmountOverflow)?;
    let ceil_120 = i128::try_from(num / 100).map_err(|_| LayerZeroError::AmountOverflow)?;
    Ok(policy_native_cap.min(ceil_120))
}

pub fn validate_messaging_fee(
    fee: &OftMessagingFee,
    quoted_native_fee: i128,
    native_cap: i128,
) -> Result<(), LayerZeroError> {
    if fee.zro_fee != 0 {
        return Err(LayerZeroError::NonZeroZroFee(fee.zro_fee));
    }
    if fee.native_fee <= 0 {
        return Err(LayerZeroError::InvalidNativeFee(
            "native_fee must be strictly positive",
        ));
    }
    if quoted_native_fee <= 0 {
        return Err(LayerZeroError::InvalidNativeFee(
            "quoted_native_fee must be strictly positive",
        ));
    }
    if fee.native_fee < quoted_native_fee {
        return Err(LayerZeroError::NativeFeeBelowQuoted {
            native_fee: fee.native_fee,
            quoted: quoted_native_fee,
        });
    }
    if fee.native_fee > native_cap {
        return Err(LayerZeroError::NativeFeeExceedsCap {
            native_fee: fee.native_fee,
            native_cap,
        });
    }
    Ok(())
}

pub fn validate_send_param(
    param: &OftSendParam,
    enforce_route_bounds: bool,
) -> Result<u64, LayerZeroError> {
    if param.dst_eid != SEPOLIA_EID {
        return Err(LayerZeroError::InvalidEid {
            src_eid: STELLAR_TESTNET_EID,
            dst_eid: param.dst_eid,
        });
    }
    let _ = bytes32_to_evm_address(&param.to)?;
    let amount_sd = if enforce_route_bounds {
        validate_route_amount(param.amount_ld)?
    } else {
        ld_to_sd(param.amount_ld)?
    };
    if param.min_amount_ld != param.amount_ld {
        return Err(LayerZeroError::MinAmountMismatch {
            amount_ld: param.amount_ld,
            min_amount_ld: param.min_amount_ld,
        });
    }
    let _ = validate_orbitra_lz_receive_options(&param.extra_options)?;
    if !param.compose_msg.is_empty() {
        return Err(LayerZeroError::NonEmptyComposeMsg(param.compose_msg.len()));
    }
    if !param.oft_cmd.is_empty() {
        return Err(LayerZeroError::NonEmptyOftCmd(param.oft_cmd.len()));
    }
    Ok(amount_sd)
}

pub fn compute_guid(
    nonce: u64,
    src_eid: u32,
    sender: &[u8; 32],
    dst_eid: u32,
    receiver: &[u8; 32],
) -> [u8; 32] {
    let mut preimage = [0u8; 80];
    preimage[0..8].copy_from_slice(&nonce.to_be_bytes());
    preimage[8..12].copy_from_slice(&src_eid.to_be_bytes());
    preimage[12..44].copy_from_slice(sender);
    preimage[44..48].copy_from_slice(&dst_eid.to_be_bytes());
    preimage[48..80].copy_from_slice(receiver);
    keccak256(&preimage)
}

pub fn encode_oft_message(
    send_to: &[u8; 32],
    amount_sd: u64,
    compose_msg: &[u8],
) -> Result<Vec<u8>, LayerZeroError> {
    if !compose_msg.is_empty() {
        return Err(LayerZeroError::NonEmptyComposeMsg(compose_msg.len()));
    }
    let _ = bytes32_to_evm_address(send_to)?;
    if amount_sd == 0 {
        return Err(LayerZeroError::NonPositiveAmount);
    }
    let mut out = Vec::with_capacity(OFT_MSG_BASE_LEN);
    out.extend_from_slice(send_to);
    out.extend_from_slice(&amount_sd.to_be_bytes());
    Ok(out)
}

pub fn encode_oft_packet(
    nonce: u64,
    src_eid: u32,
    sender: &[u8; 32],
    dst_eid: u32,
    receiver: &[u8; 32],
    send_to: &[u8; 32],
    amount_sd: u64,
) -> Result<Vec<u8>, LayerZeroError> {
    if nonce == 0 {
        return Err(LayerZeroError::ZeroNonce);
    }
    validate_eid_direction(src_eid, dst_eid)?;
    if *sender == [0u8; 32] {
        return Err(LayerZeroError::UnknownPeer("sender cannot be zero"));
    }
    let _ = bytes32_to_evm_address(receiver)?;
    let oft_msg = encode_oft_message(send_to, amount_sd, &[])?;
    let guid = compute_guid(nonce, src_eid, sender, dst_eid, receiver);

    let mut packet = Vec::with_capacity(OFT_PACKET_LEN);
    packet.push(PACKET_VERSION_V1);
    packet.extend_from_slice(&nonce.to_be_bytes());
    packet.extend_from_slice(&src_eid.to_be_bytes());
    packet.extend_from_slice(sender);
    packet.extend_from_slice(&dst_eid.to_be_bytes());
    packet.extend_from_slice(receiver);
    packet.extend_from_slice(&guid);
    packet.extend_from_slice(&oft_msg);
    Ok(packet)
}

pub fn validate_and_build_packet(
    cfg: &OftRouteConfig,
    param: &OftSendParam,
    fee: &OftMessagingFee,
    quoted_native_fee: i128,
    native_cap: i128,
    nonce: u64,
    enforce_route_bounds: bool,
) -> Result<Vec<u8>, LayerZeroError> {
    let wiring = cfg.validate()?;
    let amount_sd = validate_send_param(param, enforce_route_bounds)?;
    validate_messaging_fee(fee, quoted_native_fee, native_cap)?;
    encode_oft_packet(
        nonce,
        wiring.src_eid,
        &wiring.stellar_peer_raw,
        wiring.dst_eid,
        &wiring.sepolia_peer_b32,
        &param.to,
        amount_sd,
    )
}

pub fn parse_guid(raw: &[u8]) -> Result<OftPacketProof, LayerZeroError> {
    if raw.len() > STELLAR_MAX_MESSAGE_BYTES {
        return Err(LayerZeroError::MessageTooLarge(raw.len()));
    }
    if raw.len() < OFT_PACKET_LEN {
        return Err(LayerZeroError::PacketTooShort {
            actual: raw.len(),
            expected: OFT_PACKET_LEN,
        });
    }
    if raw.len() > OFT_PACKET_LEN {
        return Err(LayerZeroError::NonEmptyComposeMsg(
            raw.len() - OFT_PACKET_LEN,
        ));
    }

    let version = raw[0];
    if version != PACKET_VERSION_V1 {
        return Err(LayerZeroError::UnsupportedPacketVersion(version));
    }

    let nonce = u64::from_be_bytes(copy_8(&raw[1..9]));
    if nonce == 0 {
        return Err(LayerZeroError::ZeroNonce);
    }

    let src_eid = u32::from_be_bytes(copy_4(&raw[9..13]));
    let dst_eid = u32::from_be_bytes(copy_4(&raw[45..49]));
    validate_eid_direction(src_eid, dst_eid)?;

    let sender = copy_32(&raw[13..45]);
    if sender == [0u8; 32] {
        return Err(LayerZeroError::UnknownPeer("sender cannot be zero"));
    }

    let receiver = copy_32(&raw[49..81]);
    let _ = bytes32_to_evm_address(&receiver)?;

    let guid = copy_32(&raw[81..113]);
    let expected_guid = compute_guid(nonce, src_eid, &sender, dst_eid, &receiver);
    if guid != expected_guid {
        return Err(LayerZeroError::InvalidGuid {
            expected: expected_guid,
            actual: guid,
        });
    }

    let send_to = copy_32(&raw[113..145]);
    let beneficiary = bytes32_to_evm_address(&send_to)?;
    let amount_sd = u64::from_be_bytes(copy_8(&raw[145..153]));
    let amount_ld = sd_to_ld(amount_sd)?;

    Ok(OftPacketProof {
        version,
        nonce,
        src_eid,
        dst_eid,
        sender,
        receiver,
        guid,
        send_to,
        beneficiary,
        amount_sd,
        amount_ld,
    })
}

pub fn verify_packet_peers(
    proof: &OftPacketProof,
    wiring: &ValidatedOftWiring,
) -> Result<(), LayerZeroError> {
    if proof.sender != wiring.stellar_peer_raw {
        return Err(LayerZeroError::WrongPeer {
            side: "stellar",
            expected: wiring.stellar_peer_raw,
            actual: proof.sender,
        });
    }
    if proof.receiver != wiring.sepolia_peer_b32 {
        return Err(LayerZeroError::WrongPeer {
            side: "sepolia",
            expected: wiring.sepolia_peer_b32,
            actual: proof.receiver,
        });
    }
    Ok(())
}

pub fn evm_address_to_bytes32(addr: &[u8; 20]) -> [u8; 32] {
    let mut out = [0u8; 32];
    out[12..32].copy_from_slice(addr);
    out
}

pub fn bytes32_to_evm_address(b32: &[u8; 32]) -> Result<[u8; 20], LayerZeroError> {
    if b32[0..12] != [0u8; 12] {
        return Err(LayerZeroError::InvalidAddress(
            "EVM bytes32 peer/recipient must have 12 leading zero bytes",
        ));
    }
    let mut out = [0u8; 20];
    out.copy_from_slice(&b32[12..32]);
    if out == [0u8; 20] {
        return Err(LayerZeroError::InvalidAddress("EVM address cannot be zero"));
    }
    Ok(out)
}

pub fn decode_stellar_strkey(
    strkey: &str,
    expected: Option<StellarAddressKind>,
) -> Result<[u8; 32], LayerZeroError> {
    let bytes = strkey.as_bytes();
    if bytes.len() != 56 {
        return Err(LayerZeroError::InvalidStrKey(
            "Stellar StrKey must be 56 characters",
        ));
    }
    let (expected_version, kind) = match bytes[0] {
        b'G' => (6u8 << 3, StellarAddressKind::Account),
        b'C' => (2u8 << 3, StellarAddressKind::Contract),
        _ => {
            return Err(LayerZeroError::InvalidStrKey(
                "Stellar StrKey must start with G or C",
            ))
        }
    };
    if let Some(exp) = expected {
        if exp != kind {
            return Err(LayerZeroError::InvalidStrKey(
                "unexpected Stellar StrKey kind",
            ));
        }
    }

    let mut raw = [0u8; 35];
    let mut bit_buf: u32 = 0;
    let mut bits: u32 = 0;
    let mut out_idx = 0usize;

    for &ch in bytes {
        let val = match ch {
            b'A'..=b'Z' => ch - b'A',
            b'2'..=b'7' => 26 + (ch - b'2'),
            _ => {
                return Err(LayerZeroError::InvalidStrKey(
                    "invalid base32 character in StrKey",
                ))
            }
        };
        bit_buf = (bit_buf << 5) | u32::from(val);
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            raw[out_idx] = ((bit_buf >> bits) & 0xff) as u8;
            out_idx += 1;
        }
    }
    if out_idx != 35 || bits != 0 {
        return Err(LayerZeroError::InvalidStrKey("malformed StrKey length"));
    }
    if raw[0] != expected_version {
        return Err(LayerZeroError::InvalidStrKey(
            "StrKey version byte mismatch",
        ));
    }
    let expected_crc = crc16_xmodem(&raw[..33]);
    let actual_crc = u16::from_le_bytes([raw[33], raw[34]]);
    if expected_crc != actual_crc {
        return Err(LayerZeroError::InvalidStrKey(
            "invalid StrKey CRC16 checksum",
        ));
    }
    Ok(copy_32(&raw[1..33]))
}

pub fn crc16_xmodem(data: &[u8]) -> u16 {
    let mut crc: u16 = 0x0000;
    for &byte in data {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            if (crc & 0x8000) != 0 {
                crc = (crc << 1) ^ 0x1021;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

pub fn encode_stellar_strkey(kind: StellarAddressKind, raw: &[u8; 32]) -> String {
    const B32: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let version = match kind {
        StellarAddressKind::Account => 6u8 << 3,
        StellarAddressKind::Contract => 2u8 << 3,
    };
    let mut payload = [0u8; 35];
    payload[0] = version;
    payload[1..33].copy_from_slice(raw);
    let crc = crc16_xmodem(&payload[..33]).to_le_bytes();
    payload[33] = crc[0];
    payload[34] = crc[1];

    let mut out = String::with_capacity(56);
    let mut bit_buf: u32 = 0;
    let mut bits: u32 = 0;
    for &byte in &payload {
        bit_buf = (bit_buf << 8) | u32::from(byte);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            let idx = ((bit_buf >> bits) & 0x1f) as usize;
            out.push(B32[idx] as char);
        }
    }
    out
}

pub fn parse_evm_address(s: &str) -> Result<[u8; 20], LayerZeroError> {
    let b = s.as_bytes();
    if b.len() != 42 || b[0] != b'0' || b[1] != b'x' {
        return Err(LayerZeroError::InvalidAddress(
            "EVM address must match ^0x[a-f0-9]{40}$",
        ));
    }
    let mut out = [0u8; 20];
    for i in 0..20 {
        let hi = hex_nibble_lower(b[2 + i * 2])?;
        let lo = hex_nibble_lower(b[2 + i * 2 + 1])?;
        out[i] = (hi << 4) | lo;
    }
    Ok(out)
}

pub fn parse_hex32(s: &str) -> Result<[u8; 32], LayerZeroError> {
    let b = s.as_bytes();
    if b.len() != 66 || b[0] != b'0' || b[1] != b'x' {
        return Err(LayerZeroError::InvalidHex);
    }
    let mut out = [0u8; 32];
    for i in 0..32 {
        let hi = hex_nibble_lower(b[2 + i * 2])?;
        let lo = hex_nibble_lower(b[2 + i * 2 + 1])?;
        out[i] = (hi << 4) | lo;
    }
    Ok(out)
}

pub fn parse_uuid(s: &str) -> Result<[u8; 16], LayerZeroError> {
    let b = s.as_bytes();
    if b.len() != 36 || b[8] != b'-' || b[13] != b'-' || b[18] != b'-' || b[23] != b'-' {
        return Err(LayerZeroError::InvalidRequest("invalid UUID format"));
    }
    let mut out = [0u8; 16];
    let mut idx = 0usize;
    let mut i = 0usize;
    while i < 36 {
        if i == 8 || i == 13 || i == 18 || i == 23 {
            i += 1;
            continue;
        }
        let hi = hex_nibble_any(b[i])?;
        let lo = hex_nibble_any(b[i + 1])?;
        out[idx] = (hi << 4) | lo;
        idx += 1;
        i += 2;
    }
    Ok(out)
}

pub fn parse_canonical_amount(s: &str) -> Result<i128, LayerZeroError> {
    let b = s.as_bytes();
    if b.is_empty() || b.len() > 38 {
        return Err(LayerZeroError::InvalidAmountFormat);
    }
    if b.len() > 1 && b[0] == b'0' {
        return Err(LayerZeroError::InvalidAmountFormat);
    }
    let mut acc: i128 = 0;
    for &ch in b {
        if !ch.is_ascii_digit() {
            return Err(LayerZeroError::InvalidAmountFormat);
        }
        acc = acc
            .checked_mul(10)
            .and_then(|v| v.checked_add(i128::from(ch - b'0')))
            .ok_or(LayerZeroError::AmountOverflow)?;
    }
    Ok(acc)
}

pub fn parse_rfc3339_utc_seconds(s: &str) -> Result<u64, LayerZeroError> {
    let b = s.as_bytes();
    if b.len() != 20
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
        || b[19] != b'Z'
    {
        return Err(LayerZeroError::InvalidRequest(
            "timestamp must match YYYY-MM-DDTHH:MM:SSZ",
        ));
    }
    let year = parse_dec_u32(&b[0..4])? as i64;
    let month = parse_dec_u32(&b[5..7])?;
    let day = parse_dec_u32(&b[8..10])?;
    let hour = parse_dec_u32(&b[11..13])?;
    let minute = parse_dec_u32(&b[14..16])?;
    let second = parse_dec_u32(&b[17..19])?;

    if year < 1970 || !(1..=12).contains(&month) || hour > 23 || minute > 59 || second > 59 {
        return Err(LayerZeroError::InvalidRequest("timestamp out of range"));
    }
    let max_day = days_in_month(year, month);
    if day == 0 || day > max_day {
        return Err(LayerZeroError::InvalidRequest("timestamp day out of range"));
    }
    let days = days_from_civil(year, month, day);
    if days < 0 {
        return Err(LayerZeroError::InvalidRequest("timestamp before epoch"));
    }
    Ok((days as u64) * 86_400
        + u64::from(hour) * 3_600
        + u64::from(minute) * 60
        + u64::from(second))
}

fn parse_dec_u32(slice: &[u8]) -> Result<u32, LayerZeroError> {
    let mut v = 0u32;
    for &ch in slice {
        if !ch.is_ascii_digit() {
            return Err(LayerZeroError::InvalidRequest("non-digit in timestamp"));
        }
        v = v * 10 + u32::from(ch - b'0');
    }
    Ok(v)
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = i64::from(month);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn hex_nibble_lower(byte: u8) -> Result<u8, LayerZeroError> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(10 + (byte - b'a')),
        _ => Err(LayerZeroError::InvalidHex),
    }
}

fn hex_nibble_any(byte: u8) -> Result<u8, LayerZeroError> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(10 + (byte - b'a')),
        b'A'..=b'F' => Ok(10 + (byte - b'A')),
        _ => Err(LayerZeroError::InvalidHex),
    }
}

pub fn hex_encode_prefixed(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(2 + bytes.len() * 2);
    out.push_str("0x");
    for &b in bytes {
        out.push(HEX[usize::from(b >> 4)] as char);
        out.push(HEX[usize::from(b & 0x0f)] as char);
    }
    out
}

fn copy_4(slice: &[u8]) -> [u8; 4] {
    let mut out = [0u8; 4];
    out.copy_from_slice(slice);
    out
}

fn copy_8(slice: &[u8]) -> [u8; 8] {
    let mut out = [0u8; 8];
    out.copy_from_slice(slice);
    out
}

fn copy_32(slice: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    out.copy_from_slice(slice);
    out
}

/// Pure-Rust FIPS 180-4 SHA-256 implementation.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];

    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(data.len() + 72);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for block in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, word) in block.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*word);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let mut a = state[0];
        let mut b = state[1];
        let mut c = state[2];
        let mut d = state[3];
        let mut e = state[4];
        let mut f = state[5];
        let mut g = state[6];
        let mut h = state[7];

        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
        state[5] = state[5].wrapping_add(f);
        state[6] = state[6].wrapping_add(g);
        state[7] = state[7].wrapping_add(h);
    }

    let mut out = [0u8; 32];
    for (i, word) in state.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

/// Pure-Rust Keccak-256 (Ethereum / LayerZero GUID hashing with 0x01 padding).
pub fn keccak256(data: &[u8]) -> [u8; 32] {
    const RATE_BYTES: usize = 136;
    const RC: [u64; 24] = [
        0x0000000000000001,
        0x0000000000008082,
        0x800000000000808a,
        0x8000000080008000,
        0x000000000000808b,
        0x0000000080000001,
        0x8000000080008081,
        0x8000000000008009,
        0x000000000000008a,
        0x0000000000000088,
        0x0000000080008009,
        0x000000008000000a,
        0x000000008000808b,
        0x800000000000008b,
        0x8000000000008089,
        0x8000000000008003,
        0x8000000000008002,
        0x8000000000000080,
        0x000000000000800a,
        0x800000008000000a,
        0x8000000080008081,
        0x8000000000008080,
        0x0000000080000001,
        0x8000000080008008,
    ];
    const RHO: [u32; 25] = [
        0, 1, 62, 28, 27, 36, 44, 6, 55, 20, 3, 10, 43, 25, 39, 41, 45, 15, 21, 8, 18, 2, 61, 56,
        14,
    ];
    const PI: [usize; 25] = [
        0, 10, 20, 5, 15, 16, 1, 11, 21, 6, 7, 17, 2, 12, 22, 23, 8, 18, 3, 13, 14, 24, 9, 19, 4,
    ];

    let mut state = [0u64; 25];
    let mut padded = Vec::with_capacity(data.len() + RATE_BYTES);
    padded.extend_from_slice(data);
    padded.push(0x01);
    while (padded.len() % RATE_BYTES) != 0 {
        padded.push(0x00);
    }
    let last_idx = padded.len() - 1;
    padded[last_idx] |= 0x80;

    for block in padded.as_chunks::<RATE_BYTES>().0 {
        for (i, chunk) in block.as_chunks::<8>().0.iter().enumerate() {
            state[i] ^= u64::from_le_bytes(*chunk);
        }
        keccak_f1600(&mut state, &RC, &RHO, &PI);
    }

    let mut out = [0u8; 32];
    for i in 0..4 {
        out[i * 8..i * 8 + 8].copy_from_slice(&state[i].to_le_bytes());
    }
    out
}

fn keccak_f1600(state: &mut [u64; 25], rc: &[u64; 24], rho: &[u32; 25], pi: &[usize; 25]) {
    for &round_const in rc {
        let mut c = [0u64; 5];
        for x in 0..5 {
            c[x] = state[x] ^ state[x + 5] ^ state[x + 10] ^ state[x + 15] ^ state[x + 20];
        }
        let mut d = [0u64; 5];
        for x in 0..5 {
            d[x] = c[(x + 4) % 5] ^ c[(x + 1) % 5].rotate_left(1);
        }
        for y in 0..5 {
            for x in 0..5 {
                state[x + 5 * y] ^= d[x];
            }
        }

        let mut b = [0u64; 25];
        for idx in 0..25 {
            b[pi[idx]] = state[idx].rotate_left(rho[idx]);
        }

        for y in 0..5 {
            let base = y * 5;
            for x in 0..5 {
                state[base + x] =
                    b[base + x] ^ ((!b[base + ((x + 1) % 5)]) & b[base + ((x + 2) % 5)]);
            }
        }
        state[0] ^= round_const;
    }
}
