use core::fmt;
use orbitra_rail_common::{ErrorCode, B32};

pub const ROUTE_ID_ITS_OUT: &str = "its-stellar-sepolia-orbax-v1";
pub const ROUTE_CODE_ITS_OUT: u32 = 4;
pub const ACTION_TRANSFER: u32 = 0;

pub const STELLAR_TESTNET_NETWORK_ID: &str = "stellar:testnet";
pub const STELLAR_TESTNET_PASSPHRASE: &str = "Test SDF Network ; September 2015";
pub const SEPOLIA_NETWORK_ID: &str = "eip155:11155111";
pub const SEPOLIA_CHAIN_ID: u64 = 11_155_111;

pub const AXELAR_STELLAR_CHAIN: &str = "stellar-2026-q1-2";
pub const AXELAR_SEPOLIA_CHAIN: &str = "ethereum-sepolia";

pub const ORBAX_SYMBOL: &str = "ORBAX";
pub const ORBAX_DECIMALS: u32 = 6;
pub const ORBAX_INITIAL_SUPPLY: i128 = 100_000_000;
pub const ORBAX_MIN_ATOMIC: i128 = 1;
pub const ORBAX_MAX_ATOMIC: i128 = 1_000_000;
pub const QUOTE_VALID_SECONDS: u64 = 120;
pub const NATIVE_CAP_CUSHION_NUM: u128 = 120;
pub const NATIVE_CAP_CUSHION_DEN: u128 = 100;
pub const NATIVE_MANAGER_TYPE: u8 = 0;
pub const MESSAGE_TYPE_INTERCHAIN_TRANSFER: u64 = 0;

pub const ORBAX_RUNTIME_ASSET_ID: &str = "runtime:ORBAX:ITS";
pub const STELLAR_NATIVE_ASSET_ID: &str = "stellar:testnet/native/XLM";

pub const STELLAR_ITS_ADDRESS: &str = "CC7LAC4S7KAPIM26WKWFSOXWLNLSG7EXTC2EVY2H2UPKSTX3Z2A7M5YP";
pub const STELLAR_GATEWAY_ADDRESS: &str =
    "CB2JYOOZPHO43R57TC5PXV22QICKIDC5NKRF62BZG2J6JYFUIQPIAYY3";
pub const STELLAR_GAS_SERVICE_ADDRESS: &str =
    "CCLZOCGHHC6F6JCZHEUP53LDQHRBPPCNRYXOVFZFS3O63OGRC47CKCGV";
pub const STELLAR_XLM_SAC_ADDRESS: &str =
    "CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC";

pub const SEPOLIA_ITS_ADDRESS: &str = "0xB5FB4BE02232B1bBA4dC8f81dc24C26980dE9e3C";
pub const SEPOLIA_GATEWAY_ADDRESS: &str = "0xe432150cce91c13a887f7D836923d5597adD8E31";
pub const SEPOLIA_GAS_SERVICE_ADDRESS: &str = "0xbE406F0189A0B4cf3A05C286473D23791Dd44Cc6";
pub const SEPOLIA_ITS_IMPL_ADDRESS: &str = "0x1b13a9baf8d3116c56ccdf3aa9049ad532a9c03d";

pub const DEPLOYED_STELLAR_ITS_WASM_SHA256: &str =
    "efab35c2a267bd2b80f089068a2a8769687fea53af0648034d5469ab36266f3b";
pub const REGISTRY_STELLAR_ITS_WASM_SHA256: &str =
    "827225d8911a0034b6059f6279453b8d6a09a9510b061026bdcbdbe19f918d0d";
pub const SEPOLIA_ITS_IMPL_CODE_SHA256: &str =
    "95419122a9a2684624ee5b8aaf1b610de2d1aa415109db902b2c0dc9068c2870";
pub const PINNED_ITS_CLIENT_CRATE_VERSION: &str = "2.1.1";
pub const REGISTRY_ITS_VERSION: &str = "1.4.1";
pub const HOST_A_SNAPSHOT_XLM_FEE_STROOPS: i128 = 817_022;

pub const MAX_ATOMIC_I128: i128 = 99_999_999_999_999_999_999_999_999_999_999_999_999;

const ITS_SALT_DOMAIN: &[u8] = b"ORBITRA/ITS/1";
const ITS_DEDUP_DOMAIN: &[u8] = b"ORBITRA/ITS/DEDUP/1\0";
const ITS_COMMAND_MAGIC: &[u8; 4] = b"OITS";
const ITS_COMMAND_VERSION: u8 = 1;
const ITS_TOKEN_ID_PREFIX: &[u8] = b"its-interchain-token-id";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StellarAddressKind {
    Account,
    Contract,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AxelarError {
    UnsupportedRoute(&'static str),
    UnsupportedChain(&'static str),
    StaleChain(&'static str),
    UntrustedRoute(&'static str),
    TokenIdMismatch,
    SpoofedManager(&'static str),
    PrecisionMismatch,
    AmountOutOfRange { amount: i128, min: i128, max: i128 },
    NonPositiveAmount,
    InvalidAmountFormat,
    AmountOverflow,
    FeeExceedsGross { fee: i128, gross: i128 },
    NetBelowMinimum { net: i128, minimum: i128 },
    NativeCapTooLow { cap: i128, required: i128 },
    NativeCapExceedsCeiling { cap: i128, ceiling: i128 },
    StaleQuote(&'static str),
    InvalidQuoteWindow(u64),
    ArbitraryDataForbidden,
    InvalidProof(&'static str),
    InvalidAddress(&'static str),
    InvalidStrKey(&'static str),
    InvalidHash(&'static str),
    InvalidTimestamp(&'static str),
    MalformedCommand(&'static str),
    UnexpectedMinter,
    DeploymentDisabled(&'static str),
}

impl AxelarError {
    pub const fn error_code(&self) -> ErrorCode {
        match self {
            Self::UnsupportedRoute(_)
            | Self::UnsupportedChain(_)
            | Self::StaleChain(_)
            | Self::UntrustedRoute(_)
            | Self::DeploymentDisabled(_) => ErrorCode::UnsupportedRoute,
            Self::TokenIdMismatch
            | Self::SpoofedManager(_)
            | Self::InvalidProof(_)
            | Self::MalformedCommand(_)
            | Self::UnexpectedMinter => ErrorCode::InvalidProof,
            Self::PrecisionMismatch
            | Self::AmountOutOfRange { .. }
            | Self::NonPositiveAmount
            | Self::InvalidAmountFormat
            | Self::AmountOverflow => ErrorCode::InvalidAmount,
            Self::FeeExceedsGross { .. }
            | Self::NetBelowMinimum { .. }
            | Self::NativeCapTooLow { .. }
            | Self::NativeCapExceedsCeiling { .. }
            | Self::ArbitraryDataForbidden => ErrorCode::PolicyDenied,
            Self::StaleQuote(_) | Self::InvalidQuoteWindow(_) => ErrorCode::StaleQuote,
            Self::InvalidAddress(_) | Self::InvalidStrKey(_) | Self::InvalidHash(_) => {
                ErrorCode::InvalidRequest
            }
            Self::InvalidTimestamp(_) => ErrorCode::InvalidRequest,
        }
    }

    pub const fn code_str(&self) -> &'static str {
        match self.error_code() {
            ErrorCode::UnsupportedRoute => "UNSUPPORTED_ROUTE",
            ErrorCode::InvalidProof => "INVALID_PROOF",
            ErrorCode::InvalidAmount => "INVALID_AMOUNT",
            ErrorCode::PolicyDenied => "POLICY_DENIED",
            ErrorCode::StaleQuote => "STALE_QUOTE",
            ErrorCode::InvalidRequest => "INVALID_REQUEST",
            _ => "INTERNAL",
        }
    }
}

impl fmt::Display for AxelarError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedRoute(msg)
            | Self::UnsupportedChain(msg)
            | Self::StaleChain(msg)
            | Self::UntrustedRoute(msg)
            | Self::SpoofedManager(msg)
            | Self::StaleQuote(msg)
            | Self::InvalidProof(msg)
            | Self::InvalidAddress(msg)
            | Self::InvalidStrKey(msg)
            | Self::InvalidHash(msg)
            | Self::InvalidTimestamp(msg)
            | Self::MalformedCommand(msg)
            | Self::DeploymentDisabled(msg) => write!(f, "{}: {}", self.code_str(), msg),
            Self::TokenIdMismatch => {
                write!(f, "{}: mismatched ITS interchain token ID", self.code_str())
            }
            Self::PrecisionMismatch => {
                write!(
                    f,
                    "{}: ITS ORBAX requires 6 decimals on both sides",
                    self.code_str()
                )
            }
            Self::AmountOutOfRange { amount, min, max } => write!(
                f,
                "{}: amount {amount} outside allowed range [{min}, {max}]",
                self.code_str()
            ),
            Self::NonPositiveAmount => write!(f, "{}: amount must be positive", self.code_str()),
            Self::InvalidAmountFormat => {
                write!(f, "{}: non-canonical atomic amount", self.code_str())
            }
            Self::AmountOverflow => write!(f, "{}: atomic amount overflow", self.code_str()),
            Self::FeeExceedsGross { fee, gross } => {
                write!(f, "{}: fee {fee} >= gross {gross}", self.code_str())
            }
            Self::NetBelowMinimum { net, minimum } => {
                write!(
                    f,
                    "{}: guaranteed net {net} < minimum {minimum}",
                    self.code_str()
                )
            }
            Self::NativeCapTooLow { cap, required } => {
                write!(
                    f,
                    "{}: native cap {cap} < required {required}",
                    self.code_str()
                )
            }
            Self::NativeCapExceedsCeiling { cap, ceiling } => {
                write!(
                    f,
                    "{}: native cap {cap} > ceiling {ceiling}",
                    self.code_str()
                )
            }
            Self::InvalidQuoteWindow(secs) => write!(
                f,
                "{}: quoteSeconds must be 120, got {secs}",
                self.code_str()
            ),
            Self::ArbitraryDataForbidden => {
                write!(
                    f,
                    "{}: arbitrary GMP calldata forbidden in H",
                    self.code_str()
                )
            }
            Self::UnexpectedMinter => {
                write!(
                    f,
                    "{}: unexpected optional or extra minter",
                    self.code_str()
                )
            }
        }
    }
}

impl std::error::Error for AxelarError {}

#[derive(Clone)]
pub struct Sha256 {
    state: [u32; 8],
    len_bits: u64,
    buf: [u8; 64],
    buf_len: usize,
}

impl Default for Sha256 {
    fn default() -> Self {
        Self::new()
    }
}

impl Sha256 {
    const H_INIT: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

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

    pub const fn new() -> Self {
        Self {
            state: Self::H_INIT,
            len_bits: 0,
            buf: [0u8; 64],
            buf_len: 0,
        }
    }

    pub fn update(&mut self, mut data: &[u8]) {
        self.len_bits = self
            .len_bits
            .wrapping_add((data.len() as u64).wrapping_mul(8));
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                Self::compress(&mut self.state, &block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            Self::compress(&mut self.state, &block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    pub fn finalize(mut self) -> B32 {
        let total_bits = self.len_bits;
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            for b in &mut self.buf[self.buf_len..64] {
                *b = 0;
            }
            let block = self.buf;
            Self::compress(&mut self.state, &block);
            self.buf_len = 0;
        }
        for b in &mut self.buf[self.buf_len..56] {
            *b = 0;
        }
        self.buf[56..64].copy_from_slice(&total_bits.to_be_bytes());
        let block = self.buf;
        Self::compress(&mut self.state, &block);
        let mut out = [0u8; 32];
        for (i, w) in self.state.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&w.to_be_bytes());
        }
        out
    }

    fn compress(state: &mut [u32; 8], block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
        for (i, &wi) in w.iter().enumerate() {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(Self::K[i])
                .wrapping_add(wi);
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
}

pub fn sha256(data: &[u8]) -> B32 {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hasher.finalize()
}

pub fn keccak256(data: &[u8]) -> B32 {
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

    let rate = 136usize;
    let mut padded = data.to_vec();
    padded.push(0x01);
    while !padded.len().is_multiple_of(rate) {
        padded.push(0);
    }
    let last = padded.len() - 1;
    padded[last] |= 0x80;

    let mut state = [0u64; 25];
    for block in padded.chunks_exact(rate) {
        for (i, chunk) in block.as_chunks::<8>().0.iter().enumerate() {
            state[i] ^= u64::from_le_bytes(*chunk);
        }
        for &rc in &RC {
            let mut c = [0u64; 5];
            for x in 0..5 {
                c[x] = state[x] ^ state[x + 5] ^ state[x + 10] ^ state[x + 15] ^ state[x + 20];
            }
            let mut d = [0u64; 5];
            for x in 0..5 {
                d[x] = c[(x + 4) % 5] ^ c[(x + 1) % 5].rotate_left(1);
            }
            for x in 0..5 {
                for y in 0..5 {
                    state[x + 5 * y] ^= d[x];
                }
            }
            let mut b = [0u64; 25];
            for i in 0..25 {
                b[PI[i]] = state[i].rotate_left(RHO[i]);
            }
            for y in 0..5 {
                let row = y * 5;
                for x in 0..5 {
                    state[row + x] = b[row + x] ^ ((!b[row + (x + 1) % 5]) & b[row + (x + 2) % 5]);
                }
            }
            state[0] ^= rc;
        }
    }

    let mut out = [0u8; 32];
    for i in 0..4 {
        out[i * 8..i * 8 + 8].copy_from_slice(&state[i].to_le_bytes());
    }
    out
}

pub fn crc16_xmodem(data: &[u8]) -> u16 {
    let mut crc: u16 = 0;
    for &byte in data {
        crc ^= (byte as u16) << 8;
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

pub fn decode_stellar_strkey(
    strkey: &str,
    expected_kind: Option<StellarAddressKind>,
) -> Result<B32, AxelarError> {
    let bytes = strkey.as_bytes();
    if bytes.len() != 56 {
        return Err(AxelarError::InvalidStrKey("StrKey must be 56 characters"));
    }
    let (expected_version, kind) = match bytes[0] {
        b'G' => (6u8 << 3, StellarAddressKind::Account),
        b'C' => (2u8 << 3, StellarAddressKind::Contract),
        _ => return Err(AxelarError::InvalidStrKey("StrKey must start with G or C")),
    };
    if let Some(expected) = expected_kind {
        if expected != kind {
            return Err(AxelarError::InvalidStrKey("unexpected Stellar StrKey kind"));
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
            _ => return Err(AxelarError::InvalidStrKey("invalid base32 character")),
        };
        bit_buf = (bit_buf << 5) | (val as u32);
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            raw[out_idx] = ((bit_buf >> bits) & 0xff) as u8;
            out_idx += 1;
        }
    }
    if out_idx != 35 || bits != 0 {
        return Err(AxelarError::InvalidStrKey("malformed StrKey length"));
    }
    if raw[0] != expected_version {
        return Err(AxelarError::InvalidStrKey("StrKey version byte mismatch"));
    }
    let expected_crc = crc16_xmodem(&raw[..33]);
    let actual_crc = u16::from_le_bytes([raw[33], raw[34]]);
    if expected_crc != actual_crc {
        return Err(AxelarError::InvalidStrKey(
            "StrKey CRC-16 checksum mismatch",
        ));
    }

    let mut payload = [0u8; 32];
    payload.copy_from_slice(&raw[1..33]);
    Ok(payload)
}

pub fn encode_stellar_strkey(kind: StellarAddressKind, payload: &B32) -> String {
    const B32_ALPHA: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let version = match kind {
        StellarAddressKind::Account => 6u8 << 3,
        StellarAddressKind::Contract => 2u8 << 3,
    };
    let mut raw = [0u8; 35];
    raw[0] = version;
    raw[1..33].copy_from_slice(payload);
    let crc = crc16_xmodem(&raw[..33]).to_le_bytes();
    raw[33] = crc[0];
    raw[34] = crc[1];

    let mut out = String::with_capacity(56);
    let mut bit_buf: u32 = 0;
    let mut bits: u32 = 0;
    for &b in &raw {
        bit_buf = (bit_buf << 8) | (b as u32);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            let idx = ((bit_buf >> bits) & 0x1f) as usize;
            out.push(B32_ALPHA[idx] as char);
        }
    }
    out
}

pub fn parse_evm_address(addr: &str) -> Result<[u8; 20], AxelarError> {
    let hex_part = addr.strip_prefix("0x").ok_or(AxelarError::InvalidAddress(
        "EVM address must start with 0x",
    ))?;
    if hex_part.len() != 40
        || !hex_part
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    {
        return Err(AxelarError::InvalidAddress(
            "canonical EVM address must be 0x plus 40 lowercase hex digits",
        ));
    }
    decode_hex_20(hex_part)
}

pub fn parse_evm_address_hex(addr: &str) -> Result<[u8; 20], AxelarError> {
    let hex_part = addr.strip_prefix("0x").ok_or(AxelarError::InvalidAddress(
        "EVM address must start with 0x",
    ))?;
    if hex_part.len() != 40 {
        return Err(AxelarError::InvalidAddress(
            "EVM address must have 40 hex digits",
        ));
    }
    decode_hex_20(hex_part)
}

pub fn format_evm_address(addr: &[u8; 20]) -> String {
    hex_encode_prefixed(addr)
}

pub fn parse_hex32(raw: &str) -> Result<B32, AxelarError> {
    let hex_part = raw
        .strip_prefix("0x")
        .ok_or(AxelarError::InvalidHash("hash must start with 0x"))?;
    if hex_part.len() != 64
        || !hex_part
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    {
        return Err(AxelarError::InvalidHash("hash must match ^0x[a-f0-9]{64}$"));
    }
    decode_hex_32(hex_part)
}

pub fn parse_hex32_raw(raw: &str) -> Result<B32, AxelarError> {
    let hex_part = raw.strip_prefix("0x").unwrap_or(raw);
    if hex_part.len() != 64 {
        return Err(AxelarError::InvalidHash("hash must have 64 hex digits"));
    }
    decode_hex_32(hex_part)
}

pub fn hex_encode_prefixed(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(2 + bytes.len() * 2);
    out.push_str("0x");
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn decode_hex_20(hex_part: &str) -> Result<[u8; 20], AxelarError> {
    let bytes = hex_part.as_bytes();
    let mut out = [0u8; 20];
    for i in 0..20 {
        let hi = hex_nibble(bytes[i * 2])?;
        let lo = hex_nibble(bytes[i * 2 + 1])?;
        out[i] = (hi << 4) | lo;
    }
    Ok(out)
}

fn decode_hex_32(hex_part: &str) -> Result<B32, AxelarError> {
    let bytes = hex_part.as_bytes();
    let mut out = [0u8; 32];
    for i in 0..32 {
        let hi = hex_nibble(bytes[i * 2])?;
        let lo = hex_nibble(bytes[i * 2 + 1])?;
        out[i] = (hi << 4) | lo;
    }
    Ok(out)
}

fn hex_nibble(byte: u8) -> Result<u8, AxelarError> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(10 + (byte - b'a')),
        b'A'..=b'F' => Ok(10 + (byte - b'A')),
        _ => Err(AxelarError::InvalidHash("invalid hex digit")),
    }
}

pub fn parse_canonical_amount(raw: &str) -> Result<i128, AxelarError> {
    let b = raw.as_bytes();
    if b.is_empty() || b.len() > 38 {
        return Err(AxelarError::InvalidAmountFormat);
    }
    if b == b"0" {
        return Ok(0);
    }
    if b[0] == b'0' || !b.iter().all(|c| c.is_ascii_digit()) {
        return Err(AxelarError::InvalidAmountFormat);
    }
    let val = raw
        .parse::<i128>()
        .map_err(|_| AxelarError::AmountOverflow)?;
    if val > MAX_ATOMIC_I128 {
        return Err(AxelarError::AmountOverflow);
    }
    Ok(val)
}

pub fn parse_rfc3339_utc_seconds(raw: &str) -> Result<u64, AxelarError> {
    let b = raw.as_bytes();
    if b.len() != 20
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
        || b[19] != b'Z'
    {
        return Err(AxelarError::InvalidTimestamp(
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
        return Err(AxelarError::InvalidTimestamp(
            "timestamp components out of range",
        ));
    }
    let max_day = days_in_month(year, month);
    if day == 0 || day > max_day {
        return Err(AxelarError::InvalidTimestamp("timestamp day out of range"));
    }
    let days = days_from_civil(year, month, day);
    Ok(days * 86_400 + (hour as u64) * 3_600 + (minute as u64) * 60 + (second as u64))
}

fn parse_dec_u32(bytes: &[u8]) -> Result<u32, AxelarError> {
    let mut acc = 0u32;
    for &b in bytes {
        if !b.is_ascii_digit() {
            return Err(AxelarError::InvalidTimestamp("non-digit in timestamp"));
        }
        acc = acc * 10 + (b - b'0') as u32;
    }
    Ok(acc)
}

fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

fn days_from_civil(year: i64, month: u32, day: u32) -> u64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = month as i64;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + (day as i64) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    (era * 146_097 + doe - 719_468) as u64
}

pub fn stellar_testnet_network_hash() -> B32 {
    sha256(STELLAR_TESTNET_PASSPHRASE.as_bytes())
}

pub fn frozen_stellar_its() -> Result<B32, AxelarError> {
    decode_stellar_strkey(STELLAR_ITS_ADDRESS, Some(StellarAddressKind::Contract))
}

pub fn frozen_stellar_gateway() -> Result<B32, AxelarError> {
    decode_stellar_strkey(STELLAR_GATEWAY_ADDRESS, Some(StellarAddressKind::Contract))
}

pub fn frozen_stellar_gas_service() -> Result<B32, AxelarError> {
    decode_stellar_strkey(
        STELLAR_GAS_SERVICE_ADDRESS,
        Some(StellarAddressKind::Contract),
    )
}

pub fn frozen_stellar_xlm_sac() -> Result<B32, AxelarError> {
    decode_stellar_strkey(STELLAR_XLM_SAC_ADDRESS, Some(StellarAddressKind::Contract))
}

pub fn frozen_sepolia_its() -> Result<[u8; 20], AxelarError> {
    parse_evm_address_hex(SEPOLIA_ITS_ADDRESS)
}

pub fn frozen_sepolia_gateway() -> Result<[u8; 20], AxelarError> {
    parse_evm_address_hex(SEPOLIA_GATEWAY_ADDRESS)
}

pub fn frozen_sepolia_gas_service() -> Result<[u8; 20], AxelarError> {
    parse_evm_address_hex(SEPOLIA_GAS_SERVICE_ADDRESS)
}

pub fn frozen_sepolia_its_impl() -> Result<[u8; 20], AxelarError> {
    parse_evm_address_hex(SEPOLIA_ITS_IMPL_ADDRESS)
}

/// Computes `Salt = SHA256(ASCII "ORBITRA/ITS/1" || raw epoch[32])` per `axelar.md`.
pub fn derive_its_salt(epoch: &B32) -> B32 {
    let mut preimage = [0u8; 45];
    preimage[..13].copy_from_slice(ITS_SALT_DOMAIN);
    preimage[13..45].copy_from_slice(epoch);
    sha256(&preimage)
}

pub fn checked_derive_its_salt(epoch: &B32) -> Result<B32, AxelarError> {
    if *epoch == [0u8; 32] {
        return Err(AxelarError::InvalidProof("epoch must be non-zero"));
    }
    Ok(derive_its_salt(epoch))
}

/// Validates exact case-sensitive Axelar chain names (`stellar-2026-q1-2` -> `ethereum-sepolia`).
pub fn validate_trusted_chains(
    source_chain: &str,
    destination_chain: &str,
) -> Result<(), AxelarError> {
    if source_chain != AXELAR_STELLAR_CHAIN {
        if source_chain.eq_ignore_ascii_case(AXELAR_STELLAR_CHAIN)
            || source_chain.starts_with("stellar")
        {
            return Err(AxelarError::StaleChain(
                "stale or wrong-case Stellar Axelar chain name",
            ));
        }
        return Err(AxelarError::UnsupportedChain(
            "source chain must equal exact stellar-2026-q1-2",
        ));
    }
    if destination_chain != AXELAR_SEPOLIA_CHAIN {
        if destination_chain.eq_ignore_ascii_case(AXELAR_SEPOLIA_CHAIN) {
            return Err(AxelarError::UnsupportedChain(
                "destination chain name casing mismatch for ethereum-sepolia",
            ));
        }
        return Err(AxelarError::UnsupportedChain(
            "destination chain must equal exact ethereum-sepolia",
        ));
    }
    Ok(())
}

/// Deterministic Stellar ITS interchain token ID derivation for `(chain_name, deployer_strkey, salt)`.
///
/// Live deployments confirm the resulting `token_id` directly from `interchain_token_id(deployer, salt)`
/// on `CC7LAC4...`. Locally this enforces exact chain-name pinning (`stellar-2026-q1-2`), StrKey validity,
/// and non-zero salt without silent fallback.
pub fn interchain_token_id(
    chain_name: &str,
    deployer_strkey: &str,
    salt: &B32,
) -> Result<B32, AxelarError> {
    if chain_name != AXELAR_STELLAR_CHAIN {
        if chain_name.eq_ignore_ascii_case(AXELAR_STELLAR_CHAIN)
            || chain_name.starts_with("stellar")
        {
            return Err(AxelarError::StaleChain(
                "stale or wrong-case Stellar chain name in interchain_token_id",
            ));
        }
        return Err(AxelarError::UnsupportedChain(
            "interchain_token_id requires exact stellar-2026-q1-2",
        ));
    }
    if *salt == [0u8; 32] {
        return Err(AxelarError::InvalidProof("ITS salt must be non-zero"));
    }
    let prefix = keccak256(ITS_TOKEN_ID_PREFIX);
    let chain_hash = keccak256(chain_name.as_bytes());
    let (kind_tag, payload) = match deployer_strkey.as_bytes().first() {
        Some(b'G') => (
            0u32.to_be_bytes(),
            decode_stellar_strkey(deployer_strkey, Some(StellarAddressKind::Account))?,
        ),
        Some(b'C') => (
            1u32.to_be_bytes(),
            decode_stellar_strkey(deployer_strkey, Some(StellarAddressKind::Contract))?,
        ),
        _ => {
            return Err(AxelarError::InvalidStrKey(
                "deployer StrKey must start with G or C",
            ))
        }
    };
    let mut buf = Vec::with_capacity(32 + 32 + 4 + 32 + 32);
    buf.extend_from_slice(&prefix);
    buf.extend_from_slice(&chain_hash);
    buf.extend_from_slice(&kind_tag);
    buf.extend_from_slice(&payload);
    buf.extend_from_slice(salt);
    Ok(keccak256(&buf))
}

/// Computes Solidity ITS `keccak256(abi.encode(PREFIX_INTERCHAIN_TOKEN_ID, sender, salt))`.
pub fn evm_interchain_token_id(sender: [u8; 20], salt: &B32) -> Result<B32, AxelarError> {
    if sender == [0u8; 20] {
        return Err(AxelarError::InvalidAddress("EVM deployer must be non-zero"));
    }
    if *salt == [0u8; 32] {
        return Err(AxelarError::InvalidProof("ITS salt must be non-zero"));
    }
    let prefix = keccak256(ITS_TOKEN_ID_PREFIX);
    let mut encoded = [0u8; 96];
    encoded[0..32].copy_from_slice(&prefix);
    encoded[44..64].copy_from_slice(&sender);
    encoded[64..96].copy_from_slice(salt);
    Ok(keccak256(&encoded))
}

/// Deduplication key per `axelar.md`: `source_chain`, `message_id`, and `command_id`.
pub fn dedup_key(
    source_chain: &str,
    message_id: &str,
    command_id: &B32,
) -> Result<B32, AxelarError> {
    if source_chain != AXELAR_STELLAR_CHAIN {
        return Err(AxelarError::UnsupportedChain(
            "dedup key requires exact stellar-2026-q1-2",
        ));
    }
    if message_id.is_empty() || *command_id == [0u8; 32] {
        return Err(AxelarError::InvalidProof(
            "message_id and command_id must be non-empty/non-zero",
        ));
    }
    let mut preimage =
        Vec::with_capacity(ITS_DEDUP_DOMAIN.len() + 8 + source_chain.len() + message_id.len() + 32);
    preimage.extend_from_slice(ITS_DEDUP_DOMAIN);
    preimage.extend_from_slice(&(source_chain.len() as u32).to_be_bytes());
    preimage.extend_from_slice(source_chain.as_bytes());
    preimage.extend_from_slice(&(message_id.len() as u32).to_be_bytes());
    preimage.extend_from_slice(message_id.as_bytes());
    preimage.extend_from_slice(command_id);
    Ok(sha256(&preimage))
}

pub fn compute_native_cap_ceiling(
    quoted_xlm_stroops: i128,
    policy_native_cap: Option<i128>,
) -> Result<i128, AxelarError> {
    if quoted_xlm_stroops <= 0 {
        return Err(AxelarError::NonPositiveAmount);
    }
    let num = (quoted_xlm_stroops as u128)
        .checked_mul(NATIVE_CAP_CUSHION_NUM)
        .ok_or(AxelarError::AmountOverflow)?;
    let cushion_u128 = num.div_ceil(NATIVE_CAP_CUSHION_DEN);
    let cushion = i128::try_from(cushion_u128).map_err(|_| AxelarError::AmountOverflow)?;
    Ok(match policy_native_cap {
        Some(policy_cap) => {
            if policy_cap <= 0 {
                return Err(AxelarError::NonPositiveAmount);
            }
            policy_cap.min(cushion)
        }
        None => cushion,
    })
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ItsFeeQuoteCheck<'a> {
    pub gross: i128,
    pub token_fee: i128,
    pub token_fee_cap: i128,
    pub minimum: i128,
    pub quoted_xlm_stroops: i128,
    pub native_cap: i128,
    pub policy_native_cap: Option<i128>,
    pub quoted_at_rfc3339: &'a str,
    pub expires_at_rfc3339: &'a str,
    pub now_rfc3339: &'a str,
}

pub fn validate_its_fee_and_quote_window(check: &ItsFeeQuoteCheck<'_>) -> Result<(), AxelarError> {
    if !(ORBAX_MIN_ATOMIC..=ORBAX_MAX_ATOMIC).contains(&check.gross) {
        return Err(AxelarError::AmountOutOfRange {
            amount: check.gross,
            min: ORBAX_MIN_ATOMIC,
            max: ORBAX_MAX_ATOMIC,
        });
    }
    if check.token_fee < 0 || check.token_fee_cap < 0 || check.minimum <= 0 {
        return Err(AxelarError::NonPositiveAmount);
    }
    if check.token_fee_cap < check.token_fee {
        return Err(AxelarError::FeeExceedsGross {
            fee: check.token_fee,
            gross: check.token_fee_cap,
        });
    }
    if check.token_fee_cap >= check.gross {
        return Err(AxelarError::FeeExceedsGross {
            fee: check.token_fee_cap,
            gross: check.gross,
        });
    }
    let guaranteed_net = check
        .gross
        .checked_sub(check.token_fee_cap)
        .ok_or(AxelarError::AmountOverflow)?;
    if guaranteed_net < check.minimum {
        return Err(AxelarError::NetBelowMinimum {
            net: guaranteed_net,
            minimum: check.minimum,
        });
    }
    let ceiling = compute_native_cap_ceiling(check.quoted_xlm_stroops, check.policy_native_cap)?;
    if check.native_cap < check.quoted_xlm_stroops {
        return Err(AxelarError::NativeCapTooLow {
            cap: check.native_cap,
            required: check.quoted_xlm_stroops,
        });
    }
    if check.native_cap > ceiling {
        return Err(AxelarError::NativeCapExceedsCeiling {
            cap: check.native_cap,
            ceiling,
        });
    }

    let quoted_at = parse_rfc3339_utc_seconds(check.quoted_at_rfc3339)?;
    let expires_at = parse_rfc3339_utc_seconds(check.expires_at_rfc3339)?;
    let now = parse_rfc3339_utc_seconds(check.now_rfc3339)?;
    if expires_at <= quoted_at {
        return Err(AxelarError::InvalidQuoteWindow(0));
    }
    let window = expires_at - quoted_at;
    if window != QUOTE_VALID_SECONDS {
        return Err(AxelarError::InvalidQuoteWindow(window));
    }
    if now >= expires_at {
        return Err(AxelarError::StaleQuote("ITS quote expired after 120s"));
    }
    Ok(())
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ItsCommandExpectation {
    pub token_id: B32,
    pub sender: Option<B32>,
    pub recipient: Option<[u8; 20]>,
    pub amount: Option<i128>,
    pub native_cap: Option<i128>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ItsCommand {
    pub version: u8,
    pub command_id: B32,
    pub message_id: String,
    pub source_chain: String,
    pub destination_chain: String,
    pub source_its: B32,
    pub source_gateway: B32,
    pub source_gas_service: B32,
    pub destination_its: [u8; 20],
    pub destination_gateway: [u8; 20],
    pub destination_gas_service: [u8; 20],
    pub gas_token: B32,
    pub gas_amount: i128,
    pub token_id: B32,
    pub manager_type: u8,
    pub source_decimals: u8,
    pub destination_decimals: u8,
    pub sender: B32,
    pub recipient: [u8; 20],
    pub amount: i128,
    pub data: Vec<u8>,
}

impl ItsCommand {
    pub fn new_canonical(
        command_id: B32,
        message_id: impl Into<String>,
        token_id: B32,
        sender: B32,
        recipient: [u8; 20],
        amount: i128,
        gas_amount: i128,
    ) -> Result<Self, AxelarError> {
        Ok(Self {
            version: ITS_COMMAND_VERSION,
            command_id,
            message_id: message_id.into(),
            source_chain: AXELAR_STELLAR_CHAIN.to_string(),
            destination_chain: AXELAR_SEPOLIA_CHAIN.to_string(),
            source_its: frozen_stellar_its()?,
            source_gateway: frozen_stellar_gateway()?,
            source_gas_service: frozen_stellar_gas_service()?,
            destination_its: frozen_sepolia_its()?,
            destination_gateway: frozen_sepolia_gateway()?,
            destination_gas_service: frozen_sepolia_gas_service()?,
            gas_token: frozen_stellar_xlm_sac()?,
            gas_amount,
            token_id,
            manager_type: NATIVE_MANAGER_TYPE,
            source_decimals: ORBAX_DECIMALS as u8,
            destination_decimals: ORBAX_DECIMALS as u8,
            sender,
            recipient,
            amount,
            data: Vec::new(),
        })
    }

    pub fn encode(&self) -> Result<Vec<u8>, AxelarError> {
        let msg_bytes = self.message_id.as_bytes();
        let src_bytes = self.source_chain.as_bytes();
        let dst_bytes = self.destination_chain.as_bytes();
        if msg_bytes.len() > 256 || src_bytes.len() > 256 || dst_bytes.len() > 256 {
            return Err(AxelarError::MalformedCommand(
                "string field exceeds 256 bytes",
            ));
        }
        if self.data.len() > 4096 {
            return Err(AxelarError::ArbitraryDataForbidden);
        }
        let mut out = Vec::with_capacity(256 + msg_bytes.len() + src_bytes.len() + dst_bytes.len());
        out.extend_from_slice(ITS_COMMAND_MAGIC);
        out.push(self.version);
        out.extend_from_slice(&self.command_id);
        out.extend_from_slice(&(msg_bytes.len() as u32).to_be_bytes());
        out.extend_from_slice(msg_bytes);
        out.extend_from_slice(&(src_bytes.len() as u32).to_be_bytes());
        out.extend_from_slice(src_bytes);
        out.extend_from_slice(&(dst_bytes.len() as u32).to_be_bytes());
        out.extend_from_slice(dst_bytes);
        out.extend_from_slice(&self.source_its);
        out.extend_from_slice(&self.source_gateway);
        out.extend_from_slice(&self.source_gas_service);
        out.extend_from_slice(&self.destination_its);
        out.extend_from_slice(&self.destination_gateway);
        out.extend_from_slice(&self.destination_gas_service);
        out.extend_from_slice(&self.gas_token);
        out.extend_from_slice(&self.gas_amount.to_be_bytes());
        out.extend_from_slice(&self.token_id);
        out.push(self.manager_type);
        out.push(self.source_decimals);
        out.push(self.destination_decimals);
        out.extend_from_slice(&self.sender);
        out.extend_from_slice(&self.recipient);
        out.extend_from_slice(&self.amount.to_be_bytes());
        out.extend_from_slice(&(self.data.len() as u32).to_be_bytes());
        out.extend_from_slice(&self.data);
        Ok(out)
    }

    pub fn decode_raw(raw: &[u8]) -> Result<Self, AxelarError> {
        let mut cur = Cursor::new(raw);
        let magic = cur.take(4)?;
        if magic != ITS_COMMAND_MAGIC {
            return Err(AxelarError::MalformedCommand("invalid ITS command magic"));
        }
        let version = cur.take_u8()?;
        if version != ITS_COMMAND_VERSION {
            return Err(AxelarError::MalformedCommand(
                "unsupported ITS command version",
            ));
        }
        let command_id = cur.take_b32()?;
        let message_id = cur.take_utf8(256)?;
        let source_chain = cur.take_utf8(256)?;
        let destination_chain = cur.take_utf8(256)?;
        let source_its = cur.take_b32()?;
        let source_gateway = cur.take_b32()?;
        let source_gas_service = cur.take_b32()?;
        let destination_its = cur.take_b20()?;
        let destination_gateway = cur.take_b20()?;
        let destination_gas_service = cur.take_b20()?;
        let gas_token = cur.take_b32()?;
        let gas_amount = cur.take_i128()?;
        let token_id = cur.take_b32()?;
        let manager_type = cur.take_u8()?;
        let source_decimals = cur.take_u8()?;
        let destination_decimals = cur.take_u8()?;
        let sender = cur.take_b32()?;
        let recipient = cur.take_b20()?;
        let amount = cur.take_i128()?;
        let data_len = cur.take_u32()? as usize;
        if data_len > 4096 {
            return Err(AxelarError::ArbitraryDataForbidden);
        }
        let data = cur.take(data_len)?.to_vec();
        cur.finish()?;
        Ok(Self {
            version,
            command_id,
            message_id,
            source_chain,
            destination_chain,
            source_its,
            source_gateway,
            source_gas_service,
            destination_its,
            destination_gateway,
            destination_gas_service,
            gas_token,
            gas_amount,
            token_id,
            manager_type,
            source_decimals,
            destination_decimals,
            sender,
            recipient,
            amount,
            data,
        })
    }
}

/// Parses and strictly validates an Axelar ITS command without provider/chain fallback.
pub fn parse_command(
    raw: &[u8],
    expected: &ItsCommandExpectation,
) -> Result<ItsCommand, AxelarError> {
    let cmd = ItsCommand::decode_raw(raw)?;
    validate_command(&cmd, expected)?;
    Ok(cmd)
}

pub fn validate_command(
    cmd: &ItsCommand,
    expected: &ItsCommandExpectation,
) -> Result<(), AxelarError> {
    validate_trusted_chains(&cmd.source_chain, &cmd.destination_chain)?;

    if cmd.command_id == [0u8; 32] {
        return Err(AxelarError::InvalidProof("command_id must be non-zero"));
    }
    if cmd.message_id.is_empty() {
        return Err(AxelarError::InvalidProof("message_id must be non-empty"));
    }
    if cmd.source_its != frozen_stellar_its()? {
        return Err(AxelarError::UntrustedRoute(
            "unexpected Stellar ITS address",
        ));
    }
    if cmd.source_gateway != frozen_stellar_gateway()? {
        return Err(AxelarError::UntrustedRoute(
            "unexpected Stellar Axelar gateway address",
        ));
    }
    if cmd.source_gas_service != frozen_stellar_gas_service()? {
        return Err(AxelarError::UntrustedRoute(
            "unexpected Stellar Axelar gas service address",
        ));
    }
    if cmd.destination_its != frozen_sepolia_its()? {
        return Err(AxelarError::UntrustedRoute(
            "unexpected Sepolia ITS address",
        ));
    }
    if cmd.destination_gateway != frozen_sepolia_gateway()? {
        return Err(AxelarError::UntrustedRoute(
            "unexpected Sepolia Axelar gateway address",
        ));
    }
    if cmd.destination_gas_service != frozen_sepolia_gas_service()? {
        return Err(AxelarError::UntrustedRoute(
            "unexpected Sepolia Axelar gas service address",
        ));
    }
    if cmd.gas_token != frozen_stellar_xlm_sac()? {
        return Err(AxelarError::UntrustedRoute(
            "ITS gas token must be Stellar Testnet XLM SAC",
        ));
    }
    if cmd.gas_amount <= 0 {
        return Err(AxelarError::NonPositiveAmount);
    }
    if let Some(cap) = expected.native_cap {
        if cmd.gas_amount > cap {
            return Err(AxelarError::NativeCapExceedsCeiling {
                cap: cmd.gas_amount,
                ceiling: cap,
            });
        }
    }
    if expected.token_id == [0u8; 32] || cmd.token_id != expected.token_id {
        return Err(AxelarError::TokenIdMismatch);
    }
    if cmd.manager_type != NATIVE_MANAGER_TYPE {
        return Err(AxelarError::SpoofedManager(
            "manager type must be NativeInterchainToken (0)",
        ));
    }
    if cmd.source_decimals != ORBAX_DECIMALS as u8
        || cmd.destination_decimals != ORBAX_DECIMALS as u8
    {
        return Err(AxelarError::PrecisionMismatch);
    }
    if cmd.sender == [0u8; 32] {
        return Err(AxelarError::InvalidAddress("sender must be non-zero"));
    }
    if let Some(expected_sender) = expected.sender {
        if cmd.sender != expected_sender {
            return Err(AxelarError::InvalidProof("sender does not match treasury"));
        }
    }
    if cmd.recipient == [0u8; 20] {
        return Err(AxelarError::InvalidAddress("recipient must be non-zero"));
    }
    if let Some(expected_recipient) = expected.recipient {
        if cmd.recipient != expected_recipient {
            return Err(AxelarError::InvalidProof(
                "recipient does not match expected beneficiary",
            ));
        }
    }
    if !(ORBAX_MIN_ATOMIC..=ORBAX_MAX_ATOMIC).contains(&cmd.amount) {
        return Err(AxelarError::AmountOutOfRange {
            amount: cmd.amount,
            min: ORBAX_MIN_ATOMIC,
            max: ORBAX_MAX_ATOMIC,
        });
    }
    if let Some(expected_amount) = expected.amount {
        if cmd.amount != expected_amount {
            return Err(AxelarError::InvalidProof("amount does not match intent"));
        }
    }
    if !cmd.data.is_empty() {
        return Err(AxelarError::ArbitraryDataForbidden);
    }
    Ok(())
}

/// Encodes Axelar ITS `InterchainTransfer` GMP ABI payload:
/// `abi.encode(uint256(0), bytes32 tokenId, bytes sourceAddress, bytes destinationAddress, uint256 amount, bytes data)`.
pub fn encode_its_hub_transfer_payload(
    token_id: &B32,
    source_address: &[u8],
    destination_address: &[u8; 20],
    amount: i128,
    data: &[u8],
) -> Result<Vec<u8>, AxelarError> {
    if *token_id == [0u8; 32] {
        return Err(AxelarError::TokenIdMismatch);
    }
    if source_address.is_empty() || *destination_address == [0u8; 20] {
        return Err(AxelarError::InvalidAddress(
            "source_address and destination_address must be non-empty/non-zero",
        ));
    }
    if !(ORBAX_MIN_ATOMIC..=ORBAX_MAX_ATOMIC).contains(&amount) {
        return Err(AxelarError::AmountOutOfRange {
            amount,
            min: ORBAX_MIN_ATOMIC,
            max: ORBAX_MAX_ATOMIC,
        });
    }
    if !data.is_empty() {
        return Err(AxelarError::ArbitraryDataForbidden);
    }

    let src_padded = padded_len_32(source_address.len());
    let dst_padded = padded_len_32(destination_address.len());
    let data_padded = padded_len_32(data.len());

    let head_len = 6 * 32usize;
    let src_offset = head_len;
    let dst_offset = src_offset + 32 + src_padded;
    let data_offset = dst_offset + 32 + dst_padded;
    let total_len = data_offset + 32 + data_padded;

    let mut out = vec![0u8; total_len];
    // Word 0: messageType = 0
    out[24..32].copy_from_slice(&MESSAGE_TYPE_INTERCHAIN_TRANSFER.to_be_bytes());
    // Word 1: tokenId
    out[32..64].copy_from_slice(token_id);
    // Word 2: sourceAddress offset
    out[88..96].copy_from_slice(&(src_offset as u64).to_be_bytes());
    // Word 3: destinationAddress offset
    out[120..128].copy_from_slice(&(dst_offset as u64).to_be_bytes());
    // Word 4: amount
    out[144..160].copy_from_slice(&(amount as u128).to_be_bytes());
    // Word 5: data offset
    out[184..192].copy_from_slice(&(data_offset as u64).to_be_bytes());

    // sourceAddress bytes
    out[src_offset + 24..src_offset + 32]
        .copy_from_slice(&(source_address.len() as u64).to_be_bytes());
    out[src_offset + 32..src_offset + 32 + source_address.len()].copy_from_slice(source_address);

    // destinationAddress bytes
    out[dst_offset + 24..dst_offset + 32]
        .copy_from_slice(&(destination_address.len() as u64).to_be_bytes());
    out[dst_offset + 32..dst_offset + 32 + destination_address.len()]
        .copy_from_slice(destination_address);

    // data bytes (empty)
    out[data_offset + 24..data_offset + 32].copy_from_slice(&(data.len() as u64).to_be_bytes());
    Ok(out)
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DecodedItsHubTransferPayload {
    pub message_type: u64,
    pub token_id: B32,
    pub source_address: Vec<u8>,
    pub destination_address: [u8; 20],
    pub amount: i128,
    pub data: Vec<u8>,
}

pub fn decode_its_hub_transfer_payload(
    raw: &[u8],
) -> Result<DecodedItsHubTransferPayload, AxelarError> {
    if raw.len() < 192 || !raw.len().is_multiple_of(32) {
        return Err(AxelarError::MalformedCommand(
            "ABI payload must be a 32-byte aligned multiple >= 192 bytes",
        ));
    }
    let message_type = read_u256_u64(&raw[0..32])?;
    if message_type != MESSAGE_TYPE_INTERCHAIN_TRANSFER {
        return Err(AxelarError::UnsupportedRoute(
            "only InterchainTransfer messageType=0 is supported in H",
        ));
    }
    let mut token_id = [0u8; 32];
    token_id.copy_from_slice(&raw[32..64]);
    if token_id == [0u8; 32] {
        return Err(AxelarError::TokenIdMismatch);
    }

    let src_offset = read_u256_usize(&raw[64..96])?;
    let dst_offset = read_u256_usize(&raw[96..128])?;
    let amount_u128 = read_u256_u128(&raw[128..160])?;
    let amount = i128::try_from(amount_u128).map_err(|_| AxelarError::AmountOverflow)?;
    let data_offset = read_u256_usize(&raw[160..192])?;

    if src_offset != 192 {
        return Err(AxelarError::MalformedCommand(
            "non-canonical sourceAddress ABI offset",
        ));
    }
    let (source_address, next_after_src) = read_abi_bytes(raw, src_offset)?;
    if dst_offset != next_after_src {
        return Err(AxelarError::MalformedCommand(
            "non-canonical destinationAddress ABI offset",
        ));
    }
    let (dst_bytes, next_after_dst) = read_abi_bytes(raw, dst_offset)?;
    if data_offset != next_after_dst {
        return Err(AxelarError::MalformedCommand(
            "non-canonical data ABI offset",
        ));
    }
    let (data, end_offset) = read_abi_bytes(raw, data_offset)?;
    if end_offset != raw.len() {
        return Err(AxelarError::MalformedCommand(
            "trailing bytes in ITS transfer payload",
        ));
    }
    if dst_bytes.len() != 20 {
        return Err(AxelarError::InvalidAddress(
            "destinationAddress must be 20 bytes for Sepolia",
        ));
    }
    let mut destination_address = [0u8; 20];
    destination_address.copy_from_slice(&dst_bytes);
    if destination_address == [0u8; 20] || source_address.is_empty() {
        return Err(AxelarError::InvalidAddress(
            "source or destination address must not be zero/empty",
        ));
    }
    if !(ORBAX_MIN_ATOMIC..=ORBAX_MAX_ATOMIC).contains(&amount) {
        return Err(AxelarError::AmountOutOfRange {
            amount,
            min: ORBAX_MIN_ATOMIC,
            max: ORBAX_MAX_ATOMIC,
        });
    }
    if !data.is_empty() {
        return Err(AxelarError::ArbitraryDataForbidden);
    }

    Ok(DecodedItsHubTransferPayload {
        message_type,
        token_id,
        source_address,
        destination_address,
        amount,
        data,
    })
}

fn padded_len_32(len: usize) -> usize {
    if len == 0 {
        0
    } else {
        len.div_ceil(32) * 32
    }
}

fn read_u256_u64(word: &[u8]) -> Result<u64, AxelarError> {
    if word.len() != 32 || word[..24] != [0u8; 24] {
        return Err(AxelarError::AmountOverflow);
    }
    Ok(u64::from_be_bytes([
        word[24], word[25], word[26], word[27], word[28], word[29], word[30], word[31],
    ]))
}

fn read_u256_usize(word: &[u8]) -> Result<usize, AxelarError> {
    let val = read_u256_u64(word)?;
    usize::try_from(val).map_err(|_| AxelarError::AmountOverflow)
}

fn read_u256_u128(word: &[u8]) -> Result<u128, AxelarError> {
    if word.len() != 32 || word[..16] != [0u8; 16] {
        return Err(AxelarError::AmountOverflow);
    }
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&word[16..32]);
    Ok(u128::from_be_bytes(bytes))
}

fn read_abi_bytes(raw: &[u8], offset: usize) -> Result<(Vec<u8>, usize), AxelarError> {
    if offset.checked_add(32).is_none_or(|end| end > raw.len()) {
        return Err(AxelarError::MalformedCommand(
            "ABI bytes length out of bounds",
        ));
    }
    let len = read_u256_usize(&raw[offset..offset + 32])?;
    if len > 4096 {
        return Err(AxelarError::MalformedCommand(
            "ABI bytes length exceeds limit",
        ));
    }
    let padded = padded_len_32(len);
    let data_start = offset + 32;
    let data_end = data_start + len;
    let total_end = data_start + padded;
    if total_end > raw.len() {
        return Err(AxelarError::MalformedCommand("ABI bytes body truncated"));
    }
    if raw[data_end..total_end].iter().any(|&b| b != 0) {
        return Err(AxelarError::MalformedCommand("non-zero ABI padding"));
    }
    Ok((raw[data_start..data_end].to_vec(), total_end))
}

struct Cursor<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8], AxelarError> {
        let end = self
            .pos
            .checked_add(len)
            .ok_or(AxelarError::MalformedCommand("cursor overflow"))?;
        if end > self.buf.len() {
            return Err(AxelarError::MalformedCommand("unexpected end of command"));
        }
        let slice = &self.buf[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn take_u8(&mut self) -> Result<u8, AxelarError> {
        Ok(self.take(1)?[0])
    }

    fn take_u32(&mut self) -> Result<u32, AxelarError> {
        let b = self.take(4)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn take_i128(&mut self) -> Result<i128, AxelarError> {
        let b = self.take(16)?;
        let mut arr = [0u8; 16];
        arr.copy_from_slice(b);
        Ok(i128::from_be_bytes(arr))
    }

    fn take_b20(&mut self) -> Result<[u8; 20], AxelarError> {
        let b = self.take(20)?;
        let mut arr = [0u8; 20];
        arr.copy_from_slice(b);
        Ok(arr)
    }

    fn take_b32(&mut self) -> Result<B32, AxelarError> {
        let b = self.take(32)?;
        let mut arr = [0u8; 32];
        arr.copy_from_slice(b);
        Ok(arr)
    }

    fn take_utf8(&mut self, max_len: usize) -> Result<String, AxelarError> {
        let len = self.take_u32()? as usize;
        if len > max_len {
            return Err(AxelarError::MalformedCommand("string length exceeds max"));
        }
        let bytes = self.take(len)?;
        std::str::from_utf8(bytes)
            .map(str::to_owned)
            .map_err(|_| AxelarError::MalformedCommand("invalid UTF-8 in command"))
    }

    fn finish(self) -> Result<(), AxelarError> {
        if self.pos != self.buf.len() {
            return Err(AxelarError::MalformedCommand("trailing bytes in command"));
        }
        Ok(())
    }
}
