use core::fmt;
use orbitra_rail_common::{Action, Address, AssetId, ErrorCode, Quote, RouteId, Rules, B32};

use crate::money::{seven_to_six_outbound, Amount, MoneyError, MAX_ATOMIC_I128};

const DOMAIN_INTENT: &[u8] = b"ORBITRA/INTENT/1\0";
const DOMAIN_POLICY: &[u8] = b"ORBITRA/POLICY/1\0";
const DOMAIN_APPROVE: &[u8] = b"ORBITRA/APPROVE/1\0";
const DOMAIN_GRANT: &[u8] = b"ORBITRA/GRANT/1\0";
const DOMAIN_FUND: &[u8] = b"ORBITRA/FUND/1\0";
const DOMAIN_QUOTE: &[u8] = b"ORBITRA/QUOTE/1\0";

/// Official Stellar Testnet passphrase (`Test SDF Network ; September 2015`).
pub const STELLAR_TESTNET_PASSPHRASE: &str = "Test SDF Network ; September 2015";

/// Fixed Sepolia EVM chain ID (`11155111`).
pub const SEPOLIA_CHAIN_ID: u64 = 11_155_111;

/// Seconds per UTC day.
pub const SECONDS_PER_DAY: u64 = 86_400;

/// Errors returned by canonical encoding, parsing, and digest operations.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum IntentError {
    InvalidRequest(&'static str),
    InvalidAmount(&'static str),
    AmountUnrepresentable(&'static str),
    PolicyDenied(&'static str),
    UnsupportedRoute(&'static str),
}

impl IntentError {
    pub const fn code(&self) -> ErrorCode {
        match self {
            Self::InvalidRequest(_) => ErrorCode::InvalidRequest,
            Self::InvalidAmount(_) => ErrorCode::InvalidAmount,
            Self::AmountUnrepresentable(_) => ErrorCode::AmountUnrepresentable,
            Self::PolicyDenied(_) => ErrorCode::PolicyDenied,
            Self::UnsupportedRoute(_) => ErrorCode::UnsupportedRoute,
        }
    }

    pub const fn code_str(&self) -> &'static str {
        match self {
            Self::InvalidRequest(_) => "INVALID_REQUEST",
            Self::InvalidAmount(_) => "INVALID_AMOUNT",
            Self::AmountUnrepresentable(_) => "AMOUNT_UNREPRESENTABLE",
            Self::PolicyDenied(_) => "POLICY_DENIED",
            Self::UnsupportedRoute(_) => "UNSUPPORTED_ROUTE",
        }
    }

    pub const fn detail(&self) -> &'static str {
        match self {
            Self::InvalidRequest(msg)
            | Self::InvalidAmount(msg)
            | Self::AmountUnrepresentable(msg)
            | Self::PolicyDenied(msg)
            | Self::UnsupportedRoute(msg) => msg,
        }
    }
}

impl From<MoneyError> for IntentError {
    fn from(err: MoneyError) -> Self {
        match err {
            MoneyError::InvalidAmount(msg) => Self::InvalidAmount(msg),
            MoneyError::AmountUnrepresentable(msg) => Self::AmountUnrepresentable(msg),
            MoneyError::PolicyDenied(msg) => Self::PolicyDenied(msg),
            MoneyError::UnsupportedRoute(msg) => Self::UnsupportedRoute(msg),
        }
    }
}

impl fmt::Display for IntentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code_str(), self.detail())
    }
}

impl std::error::Error for IntentError {}

/// Pure-Rust FIPS 180-4 SHA-256 hasher.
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

    pub fn update_u32_be(&mut self, v: u32) {
        self.update(&v.to_be_bytes());
    }

    pub fn update_u64_be(&mut self, v: u64) {
        self.update(&v.to_be_bytes());
    }

    pub fn update_i128_be(&mut self, v: i128) {
        self.update(&v.to_be_bytes());
    }

    pub fn update_len_bytes(&mut self, bytes: &[u8]) -> Result<(), IntentError> {
        let len = u32::try_from(bytes.len())
            .map_err(|_| IntentError::InvalidRequest("byte field exceeds u32 length"))?;
        self.update_u32_be(len);
        self.update(bytes);
        Ok(())
    }

    pub fn update_len_str(&mut self, s: &str) -> Result<(), IntentError> {
        self.update_len_bytes(s.as_bytes())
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
        for (i, word) in self.state.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }

    fn compress(state: &mut [u32; 8], block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            let mut chunk = [0u8; 4];
            chunk.copy_from_slice(&block[i * 4..i * 4 + 4]);
            w[i] = u32::from_be_bytes(chunk);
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

/// Computes SHA-256 of `data`.
pub fn sha256(data: &[u8]) -> B32 {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hasher.finalize()
}

/// Computes SHA-256 of a Stellar network passphrase.
pub fn network_hash(passphrase: &str) -> B32 {
    sha256(passphrase.as_bytes())
}

/// Canonical Stellar StrKey kind supported by Tallyrail H.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StrKeyKind {
    Account,
    Contract,
}

/// Validates a 56-character Stellar StrKey (`G...` or `C...`) including CRC16-XMODEM checksum.
pub fn validate_strkey(strkey: &str) -> Result<StrKeyKind, IntentError> {
    let bytes = strkey.as_bytes();
    if bytes.len() != 56 {
        return Err(IntentError::InvalidRequest(
            "Stellar StrKey must be 56 characters",
        ));
    }
    let (expected_version, kind) = match bytes[0] {
        b'G' => (6u8 << 3, StrKeyKind::Account),
        b'C' => (2u8 << 3, StrKeyKind::Contract),
        _ => {
            return Err(IntentError::InvalidRequest(
                "Stellar StrKey must start with G or C",
            ))
        }
    };

    let mut raw = [0u8; 35];
    let mut bit_buf: u32 = 0;
    let mut bits: u32 = 0;
    let mut out_idx = 0usize;

    for &ch in bytes {
        let val = match ch {
            b'A'..=b'Z' => ch - b'A',
            b'2'..=b'7' => 26 + (ch - b'2'),
            _ => {
                return Err(IntentError::InvalidRequest(
                    "invalid base32 character in StrKey",
                ))
            }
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
        return Err(IntentError::InvalidRequest("malformed StrKey length"));
    }
    if raw[0] != expected_version {
        return Err(IntentError::InvalidRequest("StrKey version byte mismatch"));
    }

    let expected_crc = crc16_xmodem(&raw[..33]);
    let actual_crc = u16::from_le_bytes([raw[33], raw[34]]);
    if expected_crc != actual_crc {
        return Err(IntentError::InvalidRequest("invalid StrKey CRC16 checksum"));
    }
    Ok(kind)
}

fn crc16_xmodem(data: &[u8]) -> u16 {
    let mut crc: u16 = 0x0000;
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

/// Parses a UUID string (`8-4-4-4-12`) into 16 raw bytes.
pub fn parse_uuid(s: &str) -> Result<[u8; 16], IntentError> {
    let b = s.as_bytes();
    if b.len() != 36 || b[8] != b'-' || b[13] != b'-' || b[18] != b'-' || b[23] != b'-' {
        return Err(IntentError::InvalidRequest(
            "UUID must have canonical 8-4-4-4-12 format",
        ));
    }
    let mut out = [0u8; 16];
    let mut out_idx = 0usize;
    let mut i = 0usize;
    while i < 36 {
        if i == 8 || i == 13 || i == 18 || i == 23 {
            i += 1;
            continue;
        }
        let hi = hex_nibble_lower_or_hex(b[i], false)?;
        let lo = hex_nibble_lower_or_hex(b[i + 1], false)?;
        out[out_idx] = (hi << 4) | lo;
        out_idx += 1;
        i += 2;
    }
    Ok(out)
}

/// Parses a strict lowercase `0x`-prefixed 32-byte hex hash (`^0x[a-f0-9]{64}$`).
pub fn parse_hex32(s: &str) -> Result<B32, IntentError> {
    let b = s.as_bytes();
    if b.len() != 66 || b[0] != b'0' || b[1] != b'x' {
        return Err(IntentError::InvalidRequest(
            "hash must match ^0x[a-f0-9]{64}$",
        ));
    }
    let mut out = [0u8; 32];
    for i in 0..32 {
        let hi = hex_nibble_lower_or_hex(b[2 + i * 2], true)?;
        let lo = hex_nibble_lower_or_hex(b[2 + i * 2 + 1], true)?;
        out[i] = (hi << 4) | lo;
    }
    Ok(out)
}

/// Formats 32 bytes as lowercase `0x`-prefixed 64-hex string.
pub fn format_hex32(bytes: &B32) -> String {
    format_hex(bytes)
}

/// Parses a strict lowercase `0x`-prefixed 20-byte EVM address (`^0x[a-f0-9]{40}$`).
pub fn parse_evm_address(s: &str) -> Result<[u8; 20], IntentError> {
    let b = s.as_bytes();
    if b.len() != 42 || b[0] != b'0' || b[1] != b'x' {
        return Err(IntentError::InvalidRequest(
            "EVM address must match ^0x[a-f0-9]{40}$",
        ));
    }
    let mut out = [0u8; 20];
    for i in 0..20 {
        let hi = hex_nibble_lower_or_hex(b[2 + i * 2], true)?;
        let lo = hex_nibble_lower_or_hex(b[2 + i * 2 + 1], true)?;
        out[i] = (hi << 4) | lo;
    }
    Ok(out)
}

/// Formats 20 bytes as lowercase `0x`-prefixed 40-hex EVM address.
pub fn format_evm_address(addr: &[u8; 20]) -> String {
    format_hex(addr)
}

fn hex_nibble_lower_or_hex(byte: u8, lowercase_only: bool) -> Result<u8, IntentError> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(10 + (byte - b'a')),
        b'A'..=b'F' if !lowercase_only => Ok(10 + (byte - b'A')),
        _ => Err(IntentError::InvalidRequest("invalid hexadecimal character")),
    }
}

fn format_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(2 + bytes.len() * 2);
    out.push_str("0x");
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

/// Parses an RFC3339 UTC timestamp with second precision (`YYYY-MM-DDTHH:MM:SSZ`).
pub fn parse_rfc3339_utc_seconds(s: &str) -> Result<u64, IntentError> {
    let b = s.as_bytes();
    if b.len() != 20
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
        || b[19] != b'Z'
    {
        return Err(IntentError::InvalidRequest(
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
        return Err(IntentError::InvalidRequest(
            "timestamp components out of range",
        ));
    }
    let max_day = days_in_month(year, month);
    if day == 0 || day > max_day {
        return Err(IntentError::InvalidRequest(
            "timestamp day out of range for month",
        ));
    }

    let days = days_from_civil(year, month, day);
    if days < 0 {
        return Err(IntentError::InvalidRequest(
            "timestamp cannot precede Unix epoch",
        ));
    }
    let secs = (days as u64)
        .checked_mul(SECONDS_PER_DAY)
        .and_then(|d| d.checked_add((hour as u64) * 3600 + (minute as u64) * 60 + (second as u64)))
        .ok_or(IntentError::InvalidRequest("timestamp overflow"))?;
    Ok(secs)
}

fn parse_dec_u32(slice: &[u8]) -> Result<u32, IntentError> {
    let mut v = 0u32;
    for &b in slice {
        if !b.is_ascii_digit() {
            return Err(IntentError::InvalidRequest(
                "non-digit character in timestamp",
            ));
        }
        v = v * 10 + (b - b'0') as u32;
    }
    Ok(v)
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

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = month as i64;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + (day as i64) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Canonical numeric route code matching `RouteId` enum order (1..=4).
pub const fn route_code(route: &RouteId) -> u32 {
    match route {
        RouteId::CctpStellarSepoliaUsdcV1 => 1,
        RouteId::CctpSepoliaStellarUsdcV1 => 2,
        RouteId::OftStellarSepoliaOrblzV1 => 3,
        RouteId::ItsStellarSepoliaOrbaxV1 => 4,
    }
}

/// Converts numeric route code `1..=4` back to `RouteId`.
pub const fn route_from_code(code: u32) -> Result<RouteId, IntentError> {
    match code {
        1 => Ok(RouteId::CctpStellarSepoliaUsdcV1),
        2 => Ok(RouteId::CctpSepoliaStellarUsdcV1),
        3 => Ok(RouteId::OftStellarSepoliaOrblzV1),
        4 => Ok(RouteId::ItsStellarSepoliaOrbaxV1),
        _ => Err(IntentError::UnsupportedRoute("unknown numeric route code")),
    }
}

/// Canonical numeric action code matching `contracts.md` (`TRANSFER=0`, `REFERENCE_DEPOSIT=1`).
pub const fn action_code(action: &Action) -> u32 {
    match action {
        Action::Transfer => 0,
        Action::ReferenceDeposit => 1,
    }
}

/// Converts numeric action code (`0` or `1`) back to `Action`.
pub const fn action_from_code(code: u32) -> Result<Action, IntentError> {
    match code {
        0 => Ok(Action::Transfer),
        1 => Ok(Action::ReferenceDeposit),
        _ => Err(IntentError::UnsupportedRoute("unknown numeric action code")),
    }
}

/// Computes `deadline = min(quote_expiry, policy_end, next_utc_midnight, delegation_until?)`.
pub fn compute_deadline(
    quote_expiry: u64,
    policy_end: u64,
    now: u64,
    delegation_until: Option<u64>,
) -> Result<u64, IntentError> {
    let day = now / SECONDS_PER_DAY;
    let next_midnight = (day + 1)
        .checked_mul(SECONDS_PER_DAY)
        .ok_or(IntentError::InvalidRequest("midnight deadline overflow"))?;
    let mut deadline = quote_expiry.min(policy_end).min(next_midnight);
    if let Some(d_until) = delegation_until {
        deadline = deadline.min(d_until);
    }
    if deadline <= now {
        return Err(IntentError::PolicyDenied(
            "computed intent deadline is not in the future",
        ));
    }
    Ok(deadline)
}

/// Canonical `BoundIntent` matching `contracts.md` and `orbitra_rail_common::BoundIntent`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BoundIntent {
    pub epoch: B32,
    pub org: [u8; 16],
    pub treasury: Address,
    pub network_hash: B32,
    pub version: u32,
    pub policy_hash: B32,
    pub proposer: Address,
    pub grant_id: B32,
    pub route: u32,
    pub chain_id: u64,
    pub source_asset: AssetId,
    pub destination_asset: AssetId,
    pub gross: i128,
    pub beneficiary: [u8; 20],
    pub action: u32,
    pub handler: [u8; 20],
    pub minimum: i128,
    pub fee_cap: i128,
    pub native_cap: i128,
    pub quote_hash: B32,
    pub nonce: B32,
    pub deadline: u64,
}

impl From<orbitra_rail_common::BoundIntent> for BoundIntent {
    fn from(v: orbitra_rail_common::BoundIntent) -> Self {
        Self {
            epoch: v.epoch,
            org: v.org,
            treasury: v.treasury,
            network_hash: v.network_hash,
            version: v.version,
            policy_hash: v.policy_hash,
            proposer: v.proposer,
            grant_id: v.grant_id,
            route: v.route,
            chain_id: v.chain_id,
            source_asset: v.source_asset,
            destination_asset: v.destination_asset,
            gross: v.gross,
            beneficiary: v.beneficiary,
            action: v.action,
            handler: v.handler,
            minimum: v.minimum,
            fee_cap: v.fee_cap,
            native_cap: v.native_cap,
            quote_hash: v.quote_hash,
            nonce: v.nonce,
            deadline: v.deadline,
        }
    }
}

impl From<BoundIntent> for orbitra_rail_common::BoundIntent {
    fn from(v: BoundIntent) -> Self {
        Self {
            epoch: v.epoch,
            org: v.org,
            treasury: v.treasury,
            network_hash: v.network_hash,
            version: v.version,
            policy_hash: v.policy_hash,
            proposer: v.proposer,
            grant_id: v.grant_id,
            route: v.route,
            chain_id: v.chain_id,
            source_asset: v.source_asset,
            destination_asset: v.destination_asset,
            gross: v.gross,
            beneficiary: v.beneficiary,
            action: v.action,
            handler: v.handler,
            minimum: v.minimum,
            fee_cap: v.fee_cap,
            native_cap: v.native_cap,
            quote_hash: v.quote_hash,
            nonce: v.nonce,
            deadline: v.deadline,
        }
    }
}

impl BoundIntent {
    /// Computes canonical `ORBITRA/INTENT/1` SHA-256 digest matching Soroban `TreasuryPolicy`.
    pub fn digest(&self) -> Result<B32, IntentError> {
        let common = orbitra_rail_common::BoundIntent {
            epoch: self.epoch,
            org: self.org,
            treasury: self.treasury.clone(),
            network_hash: self.network_hash,
            version: self.version,
            policy_hash: self.policy_hash,
            proposer: self.proposer.clone(),
            grant_id: self.grant_id,
            route: self.route,
            chain_id: self.chain_id,
            source_asset: self.source_asset.clone(),
            destination_asset: self.destination_asset.clone(),
            gross: self.gross,
            beneficiary: self.beneficiary,
            action: self.action,
            handler: self.handler,
            minimum: self.minimum,
            fee_cap: self.fee_cap,
            native_cap: self.native_cap,
            quote_hash: self.quote_hash,
            nonce: self.nonce,
            deadline: self.deadline,
        };
        digest_common_intent(&common)
    }

    /// Validates intent economics, precision, route/action rules, and computes canonical digest.
    pub fn validate_and_digest(&self) -> Result<B32, IntentError> {
        validate_intent_fields(
            self.route,
            self.chain_id,
            &self.source_asset,
            &self.destination_asset,
            self.gross,
            self.beneficiary,
            self.action,
            self.handler,
            self.minimum,
            self.fee_cap,
            self.native_cap,
        )?;
        self.digest()
    }
}

/// Extension trait allowing `digest()` directly on `orbitra_rail_common::BoundIntent`.
pub trait BoundIntentDigest {
    fn digest(&self) -> Result<B32, IntentError>;
}

impl BoundIntentDigest for orbitra_rail_common::BoundIntent {
    fn digest(&self) -> Result<B32, IntentError> {
        digest_common_intent(self)
    }
}

impl BoundIntentDigest for BoundIntent {
    fn digest(&self) -> Result<B32, IntentError> {
        BoundIntent::digest(self)
    }
}

/// Computes canonical `ORBITRA/INTENT/1` digest for `orbitra_rail_common::BoundIntent`.
pub fn digest_common_intent(intent: &orbitra_rail_common::BoundIntent) -> Result<B32, IntentError> {
    if validate_strkey(&intent.treasury)? != StrKeyKind::Contract {
        return Err(IntentError::InvalidRequest(
            "treasury must be a canonical C... contract StrKey",
        ));
    }
    validate_strkey(&intent.proposer)?;
    if intent.source_asset.is_empty() || intent.destination_asset.is_empty() {
        return Err(IntentError::InvalidRequest(
            "source_asset and destination_asset must be non-empty",
        ));
    }
    let _ = route_from_code(intent.route)?;
    let _ = action_from_code(intent.action)?;

    let gross = Amount::from_i128_positive(intent.gross)?;
    let minimum = Amount::from_i128(intent.minimum)?;
    let fee_cap = Amount::from_i128(intent.fee_cap)?;
    let native_cap = Amount::from_i128(intent.native_cap)?;

    let mut hasher = Sha256::new();
    hasher.update(DOMAIN_INTENT);
    hasher.update(&intent.epoch);
    hasher.update(&intent.org);
    hasher.update_len_str(&intent.treasury)?;
    hasher.update(&intent.network_hash);
    hasher.update_u32_be(intent.version);
    hasher.update(&intent.policy_hash);
    hasher.update_len_str(&intent.proposer)?;
    hasher.update(&intent.grant_id);
    hasher.update_u32_be(intent.route);
    hasher.update_u64_be(intent.chain_id);
    hasher.update_len_str(&intent.source_asset)?;
    hasher.update_len_str(&intent.destination_asset)?;
    hasher.update_i128_be(gross.as_i128());
    hasher.update(&intent.beneficiary);
    hasher.update_u32_be(intent.action);
    hasher.update(&intent.handler);
    hasher.update_i128_be(minimum.as_i128());
    hasher.update_i128_be(fee_cap.as_i128());
    hasher.update_i128_be(native_cap.as_i128());
    hasher.update(&intent.quote_hash);
    hasher.update(&intent.nonce);
    hasher.update_u64_be(intent.deadline);
    Ok(hasher.finalize())
}

#[allow(clippy::too_many_arguments)]
pub fn validate_intent_fields(
    route: u32,
    chain_id: u64,
    source_asset: &str,
    destination_asset: &str,
    gross: i128,
    beneficiary: [u8; 20],
    action: u32,
    handler: [u8; 20],
    minimum: i128,
    fee_cap: i128,
    native_cap: i128,
) -> Result<(), IntentError> {
    if chain_id != SEPOLIA_CHAIN_ID {
        return Err(IntentError::UnsupportedRoute("chain_id must be 11155111"));
    }
    if source_asset.is_empty() || destination_asset.is_empty() {
        return Err(IntentError::InvalidRequest(
            "asset identity cannot be empty",
        ));
    }
    if beneficiary == [0u8; 20] {
        return Err(IntentError::InvalidRequest("beneficiary cannot be zero"));
    }

    let route_enum = route_from_code(route)?;
    let action_enum = action_from_code(action)?;
    match (&route_enum, &action_enum) {
        (RouteId::CctpStellarSepoliaUsdcV1, Action::ReferenceDeposit) => {
            if handler == [0u8; 20] {
                return Err(IntentError::InvalidRequest(
                    "REFERENCE_DEPOSIT requires non-zero handler",
                ));
            }
        }
        (
            RouteId::CctpSepoliaStellarUsdcV1
            | RouteId::OftStellarSepoliaOrblzV1
            | RouteId::ItsStellarSepoliaOrbaxV1,
            Action::Transfer,
        ) => {
            if handler != [0u8; 20] {
                return Err(IntentError::InvalidRequest(
                    "TRANSFER requires zero handler",
                ));
            }
        }
        _ => {
            return Err(IntentError::UnsupportedRoute(
                "unsupported route and action combination",
            ));
        }
    }

    let gross_amt = Amount::from_i128_positive(gross)?;
    let min_amt = Amount::from_i128_positive(minimum)?;
    let fee_amt = Amount::from_i128(fee_cap)?;
    let _native_amt = Amount::from_i128(native_cap)?;

    if fee_amt >= gross_amt {
        return Err(IntentError::PolicyDenied(
            "fee_cap must be strictly less than gross",
        ));
    }

    match route_enum {
        RouteId::CctpStellarSepoliaUsdcV1 => {
            let gross_dest = seven_to_six_outbound(gross_amt)?;
            let fee_dest = seven_to_six_outbound(fee_amt)?;
            let net = gross_dest.checked_sub(fee_dest)?;
            if net < min_amt {
                return Err(IntentError::PolicyDenied("guaranteed net is below minimum"));
            }
        }
        RouteId::OftStellarSepoliaOrblzV1 => {
            let _ = crate::money::oft_shared_amount(gross_amt)?;
            let gross_dest = seven_to_six_outbound(gross_amt)?;
            let fee_dest = seven_to_six_outbound(fee_amt)?;
            let net = gross_dest.checked_sub(fee_dest)?;
            if net < min_amt {
                return Err(IntentError::PolicyDenied("guaranteed net is below minimum"));
            }
        }
        RouteId::ItsStellarSepoliaOrbaxV1 => {
            let net = gross_amt.checked_sub(fee_amt)?;
            if net < min_amt {
                return Err(IntentError::PolicyDenied("guaranteed net is below minimum"));
            }
        }
        RouteId::CctpSepoliaStellarUsdcV1 => {
            let gross_dest = crate::money::six_to_seven_inbound(gross_amt)?;
            let fee_dest = crate::money::six_to_seven_inbound(fee_amt)?;
            let net = gross_dest.checked_sub(fee_dest)?;
            if net < min_amt {
                return Err(IntentError::PolicyDenied("guaranteed net is below minimum"));
            }
        }
    }

    Ok(())
}

/// Computes canonical `ORBITRA/POLICY/1` digest from `orbitra_rail_common::Rules`.
pub fn policy_digest(
    epoch: B32,
    treasury: &str,
    version: u32,
    rules: &Rules,
) -> Result<B32, IntentError> {
    if version == 0 {
        return Err(IntentError::InvalidRequest("policy version must be >= 1"));
    }
    if validate_strkey(treasury)? != StrKeyKind::Contract {
        return Err(IntentError::InvalidRequest(
            "treasury must be a canonical C... contract StrKey",
        ));
    }

    let start = parse_rfc3339_utc_seconds(&rules.start)?;
    let end = parse_rfc3339_utc_seconds(&rules.end)?;
    if start >= end {
        return Err(IntentError::InvalidRequest(
            "policy start must be strictly before end",
        ));
    }
    if rules.asset.is_empty() || rules.asset.len() > 150 {
        return Err(IntentError::InvalidRequest("invalid policy asset id"));
    }

    let mut route_codes = Vec::with_capacity(rules.routes.len());
    for r in &rules.routes {
        route_codes.push(route_code(r));
    }
    validate_sorted_unique_u32(&route_codes, 1, 8, "routes")?;

    let mut ben_bytes: Vec<Vec<u8>> = Vec::with_capacity(rules.beneficiaries.len());
    for b in &rules.beneficiaries {
        if b.starts_with("0x") {
            let evm = parse_evm_address(b)?;
            if evm == [0u8; 20] {
                return Err(IntentError::InvalidRequest(
                    "beneficiary cannot be zero EVM address",
                ));
            }
            ben_bytes.push(evm.to_vec());
        } else {
            validate_strkey(b)?;
            ben_bytes.push(b.as_bytes().to_vec());
        }
    }
    validate_sorted_unique_bytes(&ben_bytes, 1, 8, "beneficiaries")?;

    let mut act_codes = Vec::with_capacity(rules.actions.len());
    for a in &rules.actions {
        act_codes.push(action_code(a));
    }
    validate_sorted_unique_u32(&act_codes, 1, 8, "actions")?;

    let per_intent = Amount::checked_positive(&rules.per_intent)?;
    let daily = Amount::checked_positive(&rules.daily)?;
    let exposure = Amount::checked_positive(&rules.exposure)?;
    if per_intent > daily || daily > exposure {
        return Err(IntentError::PolicyDenied(
            "policy caps must satisfy perIntent <= daily <= exposure",
        ));
    }
    let fee_cap = Amount::checked(&rules.fee_cap)?;
    let native_cap = Amount::checked(&rules.native_cap)?;
    let minimum = Amount::checked_positive(&rules.minimum)?;

    let mut approver_bytes: Vec<Vec<u8>> = Vec::with_capacity(rules.approvers.len());
    for a in &rules.approvers {
        if validate_strkey(a)? != StrKeyKind::Account {
            return Err(IntentError::InvalidRequest(
                "approver must be a G... Stellar account StrKey",
            ));
        }
        approver_bytes.push(a.as_bytes().to_vec());
    }
    validate_sorted_unique_bytes(&approver_bytes, 1, 8, "approvers")?;

    if rules.threshold == 0 || (rules.threshold as usize) > rules.approvers.len() {
        return Err(IntentError::InvalidRequest(
            "threshold must be in 1..=approvers.len()",
        ));
    }

    let mut hasher = Sha256::new();
    hasher.update(DOMAIN_POLICY);
    hasher.update(&epoch);
    hasher.update_len_str(treasury)?;
    hasher.update_u32_be(version);
    hasher.update_u64_be(start);
    hasher.update_u64_be(end);
    hasher.update_len_str(&rules.asset)?;
    hasher.update_u32_be(route_codes.len() as u32);
    for rc in &route_codes {
        hasher.update_u32_be(*rc);
    }
    hasher.update_u32_be(ben_bytes.len() as u32);
    for bb in &ben_bytes {
        hasher.update_len_bytes(bb)?;
    }
    hasher.update_u32_be(act_codes.len() as u32);
    for ac in &act_codes {
        hasher.update_u32_be(*ac);
    }
    hasher.update_i128_be(per_intent.as_i128());
    hasher.update_i128_be(daily.as_i128());
    hasher.update_i128_be(exposure.as_i128());
    hasher.update_i128_be(fee_cap.as_i128());
    hasher.update_i128_be(native_cap.as_i128());
    hasher.update_i128_be(minimum.as_i128());
    hasher.update_u32_be(rules.threshold);
    hasher.update_u32_be(approver_bytes.len() as u32);
    for ab in &approver_bytes {
        hasher.update_len_bytes(ab)?;
    }
    Ok(hasher.finalize())
}

/// Computes canonical `ORBITRA/POLICY/1` digest from raw contract-shaped fields.
#[allow(clippy::too_many_arguments)]
pub fn policy_digest_raw(
    epoch: B32,
    treasury: &str,
    version: u32,
    start: u64,
    end: u64,
    asset: &[u8],
    routes: &[u32],
    beneficiaries: &[&[u8]],
    actions: &[u32],
    per_intent: i128,
    daily: i128,
    exposure: i128,
    fee_cap: i128,
    native_cap: i128,
    minimum: i128,
    threshold: u32,
    approvers: &[&str],
) -> Result<B32, IntentError> {
    if version == 0 {
        return Err(IntentError::InvalidRequest("policy version must be >= 1"));
    }
    if validate_strkey(treasury)? != StrKeyKind::Contract {
        return Err(IntentError::InvalidRequest(
            "treasury must be a canonical C... contract StrKey",
        ));
    }
    if start >= end || asset.is_empty() {
        return Err(IntentError::InvalidRequest("invalid window or asset"));
    }
    validate_sorted_unique_u32(routes, 1, 8, "routes")?;
    for &r in routes {
        let _ = route_from_code(r)?;
    }
    let ben_vecs: Vec<Vec<u8>> = beneficiaries.iter().map(|b| b.to_vec()).collect();
    validate_sorted_unique_bytes(&ben_vecs, 1, 8, "beneficiaries")?;
    validate_sorted_unique_u32(actions, 1, 8, "actions")?;
    for &a in actions {
        let _ = action_from_code(a)?;
    }
    if per_intent <= 0
        || daily <= 0
        || exposure <= 0
        || per_intent > daily
        || daily > exposure
        || per_intent > MAX_ATOMIC_I128
        || daily > MAX_ATOMIC_I128
        || exposure > MAX_ATOMIC_I128
        || !(0..=MAX_ATOMIC_I128).contains(&fee_cap)
        || !(0..=MAX_ATOMIC_I128).contains(&native_cap)
        || minimum <= 0
        || minimum > MAX_ATOMIC_I128
    {
        return Err(IntentError::InvalidAmount("invalid policy cap bounds"));
    }
    let mut app_vecs: Vec<Vec<u8>> = Vec::with_capacity(approvers.len());
    for a in approvers {
        if validate_strkey(a)? != StrKeyKind::Account {
            return Err(IntentError::InvalidRequest("approver must be G... StrKey"));
        }
        app_vecs.push(a.as_bytes().to_vec());
    }
    validate_sorted_unique_bytes(&app_vecs, 1, 8, "approvers")?;
    if threshold == 0 || (threshold as usize) > approvers.len() {
        return Err(IntentError::InvalidRequest("invalid approval threshold"));
    }

    let mut hasher = Sha256::new();
    hasher.update(DOMAIN_POLICY);
    hasher.update(&epoch);
    hasher.update_len_str(treasury)?;
    hasher.update_u32_be(version);
    hasher.update_u64_be(start);
    hasher.update_u64_be(end);
    hasher.update_len_bytes(asset)?;
    hasher.update_u32_be(routes.len() as u32);
    for &r in routes {
        hasher.update_u32_be(r);
    }
    hasher.update_u32_be(beneficiaries.len() as u32);
    for &b in beneficiaries {
        hasher.update_len_bytes(b)?;
    }
    hasher.update_u32_be(actions.len() as u32);
    for &a in actions {
        hasher.update_u32_be(a);
    }
    hasher.update_i128_be(per_intent);
    hasher.update_i128_be(daily);
    hasher.update_i128_be(exposure);
    hasher.update_i128_be(fee_cap);
    hasher.update_i128_be(native_cap);
    hasher.update_i128_be(minimum);
    hasher.update_u32_be(threshold);
    hasher.update_u32_be(approvers.len() as u32);
    for a in approvers {
        hasher.update_len_str(a)?;
    }
    Ok(hasher.finalize())
}

fn validate_sorted_unique_u32(
    items: &[u32],
    min_len: usize,
    max_len: usize,
    _label: &str,
) -> Result<(), IntentError> {
    if items.len() < min_len || items.len() > max_len {
        return Err(IntentError::InvalidRequest("list length out of bounds"));
    }
    for win in items.windows(2) {
        if win[0] >= win[1] {
            return Err(IntentError::InvalidRequest(
                "list must be strictly sorted and unique",
            ));
        }
    }
    Ok(())
}

fn validate_sorted_unique_bytes(
    items: &[Vec<u8>],
    min_len: usize,
    max_len: usize,
    _label: &str,
) -> Result<(), IntentError> {
    if items.len() < min_len || items.len() > max_len {
        return Err(IntentError::InvalidRequest("list length out of bounds"));
    }
    for item in items {
        if item.is_empty() {
            return Err(IntentError::InvalidRequest("list element cannot be empty"));
        }
    }
    for win in items.windows(2) {
        if win[0] >= win[1] {
            return Err(IntentError::InvalidRequest(
                "list must be strictly sorted by encoded bytes without duplicates",
            ));
        }
    }
    Ok(())
}

/// Computes `ORBITRA/APPROVE/1` approval payload digest:
/// `SHA-256("ORBITRA/APPROVE/1\0" || digest[32] || approver(u32 len + StrKey UTF-8) || until(u64 BE))`.
pub fn approval_payload_digest(
    digest: B32,
    approver: &str,
    until: u64,
) -> Result<B32, IntentError> {
    if validate_strkey(approver)? != StrKeyKind::Account {
        return Err(IntentError::InvalidRequest(
            "approver must be a canonical G... StrKey",
        ));
    }
    let mut hasher = Sha256::new();
    hasher.update(DOMAIN_APPROVE);
    hasher.update(&digest);
    hasher.update_len_str(approver)?;
    hasher.update_u64_be(until);
    Ok(hasher.finalize())
}

/// Computes `Grant.id = SHA-256("ORBITRA/GRANT/1\0" || org[16] || delegation_id[16])`.
pub fn grant_id(org: [u8; 16], delegation_id: [u8; 16]) -> B32 {
    let mut hasher = Sha256::new();
    hasher.update(DOMAIN_GRANT);
    hasher.update(&org);
    hasher.update(&delegation_id);
    hasher.finalize()
}

/// Assisted inbound funding payload (`ORBITRA/FUND/1`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FundingIntent {
    pub epoch: B32,
    pub org: [u8; 16],
    pub source: [u8; 20],
    pub nonce: B32,
    pub treasury: Address,
    pub amount: i128,
    pub fee_cap: i128,
    pub quote_hash: B32,
    pub deadline: u64,
}

impl FundingIntent {
    /// Computes canonical `ORBITRA/FUND/1` digest.
    pub fn digest(&self) -> Result<B32, IntentError> {
        funding_digest(self)
    }
}

/// Computes `ORBITRA/FUND/1` digest:
/// `SHA-256("ORBITRA/FUND/1\0" || epoch[32] || org[16] || source[20] || nonce[32] || treasury(u32 len + StrKey) || amount(i128>0 16B BE) || fee_cap(i128 16B BE) || quote_hash[32] || deadline(u64 BE))`.
pub fn funding_digest(funding: &FundingIntent) -> Result<B32, IntentError> {
    if funding.source == [0u8; 20] {
        return Err(IntentError::InvalidRequest(
            "funding source EVM address cannot be zero",
        ));
    }
    if validate_strkey(&funding.treasury)? != StrKeyKind::Contract {
        return Err(IntentError::InvalidRequest(
            "treasury must be a canonical C... contract StrKey",
        ));
    }
    let amount = Amount::from_i128_positive(funding.amount)?;
    let fee_cap = Amount::from_i128(funding.fee_cap)?;
    if fee_cap >= amount {
        return Err(IntentError::PolicyDenied(
            "funding fee_cap must be strictly less than amount",
        ));
    }

    let mut hasher = Sha256::new();
    hasher.update(DOMAIN_FUND);
    hasher.update(&funding.epoch);
    hasher.update(&funding.org);
    hasher.update(&funding.source);
    hasher.update(&funding.nonce);
    hasher.update_len_str(&funding.treasury)?;
    hasher.update_i128_be(amount.as_i128());
    hasher.update_i128_be(fee_cap.as_i128());
    hasher.update(&funding.quote_hash);
    hasher.update_u64_be(funding.deadline);
    Ok(hasher.finalize())
}

/// Produces RFC 8785 (JCS) canonical JSON for a validated `Quote` with keys sorted lexicographically.
pub fn canonical_quote_json(quote: &Quote) -> Result<String, IntentError> {
    let _ = parse_uuid(&quote.id)?;
    let _ = parse_uuid(&quote.org_id)?;
    let _ = parse_uuid(&quote.treasury_id)?;
    let _ = parse_uuid(&quote.account_id)?;
    let _ = Amount::checked_positive(&quote.gross)?;
    let _ = Amount::checked(&quote.fee)?;
    let _ = Amount::checked(&quote.fee_cap)?;
    let _ = Amount::checked(&quote.native_cap)?;
    let _ = Amount::checked_positive(&quote.minimum)?;
    let _ = parse_rfc3339_utc_seconds(&quote.expires_at)?;
    let _ = parse_hex32(&quote.snapshot)?;
    if quote.asset.is_empty() || quote.destination_asset.is_empty() || quote.native_asset.is_empty()
    {
        return Err(IntentError::InvalidRequest(
            "quote asset fields cannot be empty",
        ));
    }
    if quote.beneficiary.starts_with("0x") {
        let _ = parse_evm_address(&quote.beneficiary)?;
    } else {
        let _ = validate_strkey(&quote.beneficiary)?;
    }

    let route_str = match quote.route {
        RouteId::CctpStellarSepoliaUsdcV1 => "cctp-stellar-sepolia-usdc-v1",
        RouteId::CctpSepoliaStellarUsdcV1 => "cctp-sepolia-stellar-usdc-v1",
        RouteId::OftStellarSepoliaOrblzV1 => "oft-stellar-sepolia-orblz-v1",
        RouteId::ItsStellarSepoliaOrbaxV1 => "its-stellar-sepolia-orbax-v1",
    };
    let action_str = match quote.action {
        Action::Transfer => "TRANSFER",
        Action::ReferenceDeposit => "REFERENCE_DEPOSIT",
    };

    // RFC 8785 JCS key order (lexicographical UTF-16 code units, ascending):
    // accountId, action, asset, beneficiary, destinationAsset, expiresAt, fee, feeCap,
    // gross, id, minimum, nativeAsset, nativeCap, orgId, route, snapshot, treasuryId
    let pairs: [(&str, &str); 17] = [
        ("accountId", &quote.account_id),
        ("action", action_str),
        ("asset", &quote.asset),
        ("beneficiary", &quote.beneficiary),
        ("destinationAsset", &quote.destination_asset),
        ("expiresAt", &quote.expires_at),
        ("fee", &quote.fee),
        ("feeCap", &quote.fee_cap),
        ("gross", &quote.gross),
        ("id", &quote.id),
        ("minimum", &quote.minimum),
        ("nativeAsset", &quote.native_asset),
        ("nativeCap", &quote.native_cap),
        ("orgId", &quote.org_id),
        ("route", route_str),
        ("snapshot", &quote.snapshot),
        ("treasuryId", &quote.treasury_id),
    ];

    let mut out = String::from("{");
    for (idx, (key, val)) in pairs.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        push_jcs_string(&mut out, key);
        out.push(':');
        push_jcs_string(&mut out, val);
    }
    out.push('}');
    Ok(out)
}

fn push_jcs_string(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                use core::fmt::Write;
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Computes `QuoteHash = SHA-256("ORBITRA/QUOTE/1\0" || RFC8785(Quote))`.
pub fn quote_hash(quote: &Quote) -> Result<B32, IntentError> {
    let canonical = canonical_quote_json(quote)?;
    let mut hasher = Sha256::new();
    hasher.update(DOMAIN_QUOTE);
    hasher.update(canonical.as_bytes());
    Ok(hasher.finalize())
}

const DOMAIN_INTENT_V2: &[u8] = b"ORBITRA/INTENT/2\0";
const DOMAIN_LEGS: &[u8] = b"ORBITRA/LEGS/1\0";
/// Maximum number of payee legs; positions are `0..count` with no holes.
pub const MAX_LEGS: usize = 5;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AllocationKind {
    Fixed = 1,
    Bps = 2,
}

/// One payee leg of an `ORBITRA/INTENT/2` intent.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IntentLeg {
    pub position: u8,
    pub payee_version_digest: B32,
    pub network: String,
    /// D-070 typed beneficiary: kind byte + raw payload (0x01 EVM 20 B, 0x02 Stellar 32 B).
    pub beneficiary: Vec<u8>,
    pub allocation_kind: AllocationKind,
    pub value: i128,
    pub minimum: i128,
    pub action: u32,
    pub adapter_version_hash: B32,
}

/// `ORBITRA/INTENT/2`: the v1 body plus bound authority, fee, quote and leg commitments.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IntentV2 {
    pub base: BoundIntent,
    pub policy_authority_epoch: u64,
    pub route_config_revision: u64,
    pub source_scale: u8,
    pub dest_scale: u8,
    pub vault_identity: B32,
    pub adapter_code_hash: B32,
    pub rule_snapshot: B32,
    pub obligation_commitment: B32,
    pub payee_version_digest: B32,
    pub quote_valid_until: u64,
    pub max_quote_age: u64,
    pub provider_fee_ceiling: i128,
    pub requested_sponsor_fee: i128,
    pub sponsor_ceiling: i128,
    pub sponsor_bps: u16,
    pub total_fee_bps: u16,
    pub fee_payer_commitment: B32,
    pub legs: Vec<IntentLeg>,
}

/// D-070: accepts only kind 0x01 with 20 payload bytes or kind 0x02 with 32 payload bytes.
pub fn typed_beneficiary(raw: &[u8]) -> Result<&[u8], IntentError> {
    match raw.split_first() {
        Some((1, p)) if p.len() == 20 => Ok(raw),
        Some((2, p)) if p.len() == 32 => Ok(raw),
        _ => Err(IntentError::InvalidRequest("invalid typed beneficiary")),
    }
}

fn put_len(buf: &mut Vec<u8>, bytes: &[u8]) -> Result<(), IntentError> {
    let len = u32::try_from(bytes.len())
        .map_err(|_| IntentError::InvalidRequest("byte field exceeds u32 length"))?;
    buf.extend_from_slice(&len.to_be_bytes());
    buf.extend_from_slice(bytes);
    Ok(())
}

fn put_amount(buf: &mut Vec<u8>, v: i128) -> Result<(), IntentError> {
    buf.extend_from_slice(&Amount::from_i128(v)?.as_i128().to_be_bytes());
    Ok(())
}

/// Ordered `ORBITRA/LEGS/1` digest. Does not check position order (golden fixtures pin the
/// digest of an unordered set); use [`IntentV2::signable_digest`] or [`IntentV2::deny_reason`].
pub fn legs_digest(legs: &[IntentLeg]) -> Result<B32, IntentError> {
    let count =
        u8::try_from(legs.len()).map_err(|_| IntentError::InvalidRequest("too many legs"))?;
    let mut b = DOMAIN_LEGS.to_vec();
    b.push(count);
    for l in legs {
        b.push(l.position);
        b.extend_from_slice(&l.payee_version_digest);
        put_len(&mut b, l.network.as_bytes())?;
        put_len(&mut b, typed_beneficiary(&l.beneficiary)?)?;
        b.push(l.allocation_kind as u8);
        put_amount(&mut b, l.value)?;
        put_amount(&mut b, l.minimum)?;
        b.extend_from_slice(&l.action.to_be_bytes());
        b.extend_from_slice(&l.adapter_version_hash);
    }
    Ok(sha256(&b))
}

impl IntentV2 {
    /// Exact signed bytes: v2 domain, unchanged v1 body, then the v2 tail.
    pub fn preimage(&self) -> Result<Vec<u8>, IntentError> {
        let i = &self.base;
        i.digest()?; // same v1 validation (StrKeys, route, action, amount bounds)
        let mut b = DOMAIN_INTENT_V2.to_vec();
        b.extend_from_slice(&i.epoch);
        b.extend_from_slice(&i.org);
        put_len(&mut b, i.treasury.as_bytes())?;
        b.extend_from_slice(&i.network_hash);
        b.extend_from_slice(&i.version.to_be_bytes());
        b.extend_from_slice(&i.policy_hash);
        put_len(&mut b, i.proposer.as_bytes())?;
        b.extend_from_slice(&i.grant_id);
        b.extend_from_slice(&i.route.to_be_bytes());
        b.extend_from_slice(&i.chain_id.to_be_bytes());
        put_len(&mut b, i.source_asset.as_bytes())?;
        put_len(&mut b, i.destination_asset.as_bytes())?;
        put_amount(&mut b, i.gross)?;
        b.extend_from_slice(&i.beneficiary);
        b.extend_from_slice(&i.action.to_be_bytes());
        b.extend_from_slice(&i.handler);
        put_amount(&mut b, i.minimum)?;
        put_amount(&mut b, i.fee_cap)?;
        put_amount(&mut b, i.native_cap)?;
        b.extend_from_slice(&i.quote_hash);
        b.extend_from_slice(&i.nonce);
        b.extend_from_slice(&i.deadline.to_be_bytes());
        b.extend_from_slice(&self.policy_authority_epoch.to_be_bytes());
        b.extend_from_slice(&self.route_config_revision.to_be_bytes());
        b.push(self.source_scale);
        b.push(self.dest_scale);
        b.extend_from_slice(&self.vault_identity);
        b.extend_from_slice(&self.adapter_code_hash);
        b.extend_from_slice(&self.rule_snapshot);
        b.extend_from_slice(&self.obligation_commitment);
        b.extend_from_slice(&self.payee_version_digest);
        b.extend_from_slice(&self.quote_valid_until.to_be_bytes());
        b.extend_from_slice(&self.max_quote_age.to_be_bytes());
        put_amount(&mut b, self.provider_fee_ceiling)?;
        put_amount(&mut b, self.requested_sponsor_fee)?;
        put_amount(&mut b, self.sponsor_ceiling)?;
        b.extend_from_slice(&self.sponsor_bps.to_be_bytes());
        b.extend_from_slice(&self.total_fee_bps.to_be_bytes());
        b.extend_from_slice(&self.fee_payer_commitment);
        b.extend_from_slice(&legs_digest(&self.legs)?);
        Ok(b)
    }

    /// `ORBITRA/INTENT/2` digest. Any altered bound field, fee, payee or route changes it.
    pub fn digest_v2(&self) -> Result<B32, IntentError> {
        Ok(sha256(&self.preimage()?))
    }

    /// The policy contract accepts one leg paying `0x01 || base.beneficiary`: rails pay that
    /// address alone. The encoding keeps `MAX_LEGS` for when a rail splits.
    fn pays_only_beneficiary(&self) -> bool {
        matches!(&self.legs[..], [l] if l.beneficiary.split_first()
            == Some((&1, &self.base.beneficiary[..])))
    }

    /// Digest for signing: like [`Self::digest_v2`] but rejects legs the contract refuses,
    /// so one leg set has exactly one signable encoding.
    pub fn signable_digest(&self) -> Result<B32, IntentError> {
        if self
            .legs
            .iter()
            .enumerate()
            .any(|(i, l)| usize::from(l.position) != i)
        {
            return Err(IntentError::InvalidRequest(
                "legs not in canonical position order",
            ));
        }
        if !self.pays_only_beneficiary() {
            return Err(IntentError::InvalidRequest(
                "need one leg paying the intent beneficiary",
            ));
        }
        self.digest_v2()
    }

    /// Mechanical pre-dispatch denial: the reference serializer's checks, then the contract's
    /// single-leg rule.
    pub fn deny_reason(
        &self,
        now: u64,
        asset_dest_scale: u8,
        expected_network_hash: &B32,
    ) -> Option<&'static str> {
        self.reference_deny_reason(now, asset_dest_scale, expected_network_hash)
            .or_else(|| (!self.pays_only_beneficiary()).then_some("INVALID_REQUEST"))
    }

    /// Encoding-level checks in the order of the reference serializer (golden vectors).
    fn reference_deny_reason(
        &self,
        now: u64,
        asset_dest_scale: u8,
        expected_network_hash: &B32,
    ) -> Option<&'static str> {
        let floor = self
            .base
            .minimum
            .checked_add(self.provider_fee_ceiling)
            .and_then(|v| v.checked_add(self.requested_sponsor_fee));
        if floor.is_none_or(|f| self.base.gross < f) {
            return Some("INVALID_AMOUNT");
        }
        if self.dest_scale != asset_dest_scale {
            return Some("AMOUNT_UNREPRESENTABLE");
        }
        if self.base.deadline <= now {
            return Some("STALE_QUOTE");
        }
        let n = self.legs.len();
        if n == 0
            || n > MAX_LEGS
            || self
                .legs
                .iter()
                .enumerate()
                .any(|(i, l)| usize::from(l.position) != i)
        {
            return Some("INVALID_REQUEST");
        }
        if &self.base.network_hash != expected_network_hash {
            return Some("INVALID_REQUEST");
        }
        self.quote_leg_fee_deny(now)
    }

    /// Quote freshness, leg and fee consistency. Distinct reasons, checked after the legacy ones.
    fn quote_leg_fee_deny(&self, now: u64) -> Option<&'static str> {
        // Quote was issued at `quote_valid_until - max_quote_age`; its age is `now - issued`.
        if now > self.quote_valid_until {
            return Some("STALE_QUOTE");
        }
        match self.quote_valid_until.checked_sub(self.max_quote_age) {
            Some(issued)
                if self.max_quote_age > 0 && now.saturating_sub(issued) <= self.max_quote_age => {}
            _ => return Some("QUOTE_AGE_EXCEEDED"),
        }
        let b = &self.base;
        let (mut bps_sum, mut fixed_sum) = (0i128, 0i128);
        for l in &self.legs {
            if l.value <= 0 {
                return Some("ZERO_LEG_VALUE");
            }
            match (l.network.split(':').next(), l.beneficiary.first()) {
                (Some("stellar"), Some(2)) | (Some("eip155"), Some(1)) => {}
                _ => return Some("BENEFICIARY_NETWORK_MISMATCH"),
            }
            if l.payee_version_digest == [0; 32] {
                return Some("PAYEE_DIGEST_MISMATCH");
            }
            let acc = if l.allocation_kind == AllocationKind::Bps {
                &mut bps_sum
            } else {
                &mut fixed_sum
            };
            match acc.checked_add(l.value) {
                Some(v) => *acc = v,
                None => return Some("LEG_SUM_OVERFLOW"),
            }
        }
        if self.payee_version_digest == [0; 32]
            || (self.legs.len() == 1
                && self.legs[0].payee_version_digest != self.payee_version_digest)
        {
            return Some("PAYEE_DIGEST_MISMATCH");
        }
        let any_bps = self
            .legs
            .iter()
            .any(|l| l.allocation_kind == AllocationKind::Bps);
        if any_bps && bps_sum != 10_000 {
            return Some("LEG_BPS_SUM");
        }
        let provider_plus_sponsor = self
            .provider_fee_ceiling
            .checked_add(self.requested_sponsor_fee);
        let fixed_fees = provider_plus_sponsor.and_then(|f| f.checked_add(fixed_sum));
        if fixed_fees.is_none_or(|t| t > b.gross) {
            return Some("LEG_FIXED_EXCEEDS_GROSS");
        }
        if provider_plus_sponsor.is_none_or(|f| f > b.fee_cap)
            || self.requested_sponsor_fee > self.sponsor_ceiling
        {
            return Some("FEE_CEILING_EXCEEDED");
        }
        let bps_ok = |fee: i128, bps: u16| {
            fee.checked_mul(10_000)
                .zip(b.gross.checked_mul(i128::from(bps)))
                .is_some_and(|(a, c)| a <= c)
        };
        if self.sponsor_bps > self.total_fee_bps
            || self.total_fee_bps > 10_000
            || !bps_ok(self.requested_sponsor_fee, self.sponsor_bps)
            || !provider_plus_sponsor.is_some_and(|f| bps_ok(f, self.total_fee_bps))
        {
            return Some("FEE_BPS_EXCEEDED");
        }
        None
    }
}

#[cfg(test)]
mod v2_tests {
    //! Golden vectors from spec/fixtures/intent-v2/golden.json. The crate has no JSON dependency,
    //! so a minimal parser (no string escapes, no floats) reads the fixture.
    use super::*;
    use std::collections::BTreeMap;

    #[derive(Clone, Debug)]
    enum J {
        S(String),
        N(i128),
        Null,
        A(Vec<J>),
        O(BTreeMap<String, J>),
    }

    fn parse(s: &mut &[u8]) -> J {
        let ws = |s: &mut &[u8]| {
            while s.first().is_some_and(|c| c.is_ascii_whitespace()) {
                *s = &s[1..];
            }
        };
        ws(s);
        let c = s[0];
        let j = match c {
            b'"' => {
                let end = s[1..].iter().position(|&c| c == b'"').unwrap();
                let v = std::str::from_utf8(&s[1..=end]).unwrap().to_owned();
                assert!(!v.contains('\\'), "escapes unsupported");
                *s = &s[end + 2..];
                J::S(v)
            }
            b'{' | b'[' => {
                *s = &s[1..];
                let (mut arr, mut obj) = (vec![], BTreeMap::new());
                loop {
                    ws(s);
                    if s[0] == b'}' || s[0] == b']' {
                        *s = &s[1..];
                        break;
                    }
                    if s[0] == b',' {
                        *s = &s[1..];
                        continue;
                    }
                    if c == b'{' {
                        let J::S(k) = parse(s) else { panic!("key") };
                        ws(s);
                        assert_eq!(s[0], b':');
                        *s = &s[1..];
                        obj.insert(k, parse(s));
                    } else {
                        arr.push(parse(s));
                    }
                }
                if c == b'{' {
                    J::O(obj)
                } else {
                    J::A(arr)
                }
            }
            b'n' => {
                *s = &s[4..];
                J::Null
            }
            b't' => {
                *s = &s[4..];
                J::N(1)
            }
            b'f' => {
                *s = &s[5..];
                J::N(0)
            }
            _ => {
                let end = s
                    .iter()
                    .position(|c| !(c.is_ascii_digit() || *c == b'-'))
                    .unwrap();
                let v = std::str::from_utf8(&s[..end]).unwrap().parse().unwrap();
                *s = &s[end..];
                J::N(v)
            }
        };
        j
    }

    impl J {
        fn get(&self, k: &str) -> &J {
            match self {
                J::O(m) => m.get(k).unwrap_or_else(|| panic!("missing {k}")),
                _ => panic!("not object"),
            }
        }
        fn s(&self) -> &str {
            match self {
                J::S(v) => v,
                _ => panic!("not string"),
            }
        }
        fn n(&self) -> i128 {
            match self {
                J::N(v) => *v,
                J::S(v) => v.parse().unwrap(),
                _ => panic!("not number"),
            }
        }
        fn a(&self) -> &[J] {
            match self {
                J::A(v) => v,
                _ => panic!("not array"),
            }
        }
    }

    fn hex(s: &str) -> Vec<u8> {
        let s = s.strip_prefix("0x").unwrap_or(s);
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }
    fn b32(s: &str) -> B32 {
        hex(s).try_into().unwrap()
    }
    fn hexs(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    fn intent(i: &J) -> IntentV2 {
        let org = i.get("org").s().replace('-', "");
        let leg = |l: &J| IntentLeg {
            position: l.get("position").n() as u8,
            payee_version_digest: b32(l.get("payeeVersionDigest").s()),
            network: l.get("network").s().to_owned(),
            beneficiary: hex(l.get("beneficiary").s()),
            allocation_kind: if l.get("allocationKind").s() == "bps" {
                AllocationKind::Bps
            } else {
                AllocationKind::Fixed
            },
            value: l.get("value").n(),
            minimum: l.get("minimum").n(),
            action: l.get("action").n() as u32,
            adapter_version_hash: b32(l.get("adapterVersionHash").s()),
        };
        IntentV2 {
            base: BoundIntent {
                epoch: b32(i.get("epoch").s()),
                org: hex(&org).try_into().unwrap(),
                treasury: i.get("treasury").s().to_owned(),
                network_hash: b32(i.get("networkHash").s()),
                version: i.get("version").n() as u32,
                policy_hash: b32(i.get("policyHash").s()),
                proposer: i.get("proposer").s().to_owned(),
                grant_id: b32(i.get("grantId").s()),
                route: i.get("route").n() as u32,
                chain_id: i.get("chainId").n() as u64,
                source_asset: i.get("sourceAsset").s().to_owned(),
                destination_asset: i.get("destinationAsset").s().to_owned(),
                gross: i.get("gross").n(),
                beneficiary: hex(i.get("beneficiary").s()).try_into().unwrap(),
                action: i.get("action").n() as u32,
                handler: hex(i.get("handler").s()).try_into().unwrap(),
                minimum: i.get("minimum").n(),
                fee_cap: i.get("feeCap").n(),
                native_cap: i.get("nativeCap").n(),
                quote_hash: b32(i.get("quoteHash").s()),
                nonce: b32(i.get("nonce").s()),
                deadline: i.get("deadline").n() as u64,
            },
            policy_authority_epoch: i.get("policyAuthorityEpoch").n() as u64,
            route_config_revision: i.get("routeConfigRevision").n() as u64,
            source_scale: i.get("sourceScale").n() as u8,
            dest_scale: i.get("destScale").n() as u8,
            vault_identity: b32(i.get("vaultIdentity").s()),
            adapter_code_hash: b32(i.get("adapterCodeHash").s()),
            rule_snapshot: b32(i.get("ruleSnapshot").s()),
            obligation_commitment: b32(i.get("obligationCommitment").s()),
            payee_version_digest: b32(i.get("payeeVersionDigest").s()),
            quote_valid_until: i.get("quoteValidUntil").n() as u64,
            max_quote_age: i.get("maxQuoteAge").n() as u64,
            provider_fee_ceiling: i.get("providerFeeCeiling").n(),
            requested_sponsor_fee: i.get("requestedSponsorFee").n(),
            sponsor_ceiling: i.get("sponsorCeiling").n(),
            sponsor_bps: i.get("sponsorBps").n() as u16,
            total_fee_bps: i.get("totalFeeBps").n() as u16,
            fee_payer_commitment: b32(i.get("feePayerCommitment").s()),
            legs: i.get("legs").a().iter().map(leg).collect(),
        }
    }

    fn golden() -> J {
        parse(&mut include_str!("../../../spec/fixtures/intent-v2/golden.json").as_bytes())
    }

    #[test]
    fn golden_vectors_match_preimage_digest_and_deny_reason() {
        let g = golden();
        let ctx = g.get("context");
        let (now, scale, net) = (
            ctx.get("now").n() as u64,
            ctx.get("assetDestScale").n() as u8,
            b32(ctx.get("expectedNetworkHash").s()),
        );
        let cases = g.get("cases").a();
        assert_eq!(cases.len(), 8);
        for c in cases {
            let id = c.get("id").s();
            let v2 = intent(c.get("intent"));
            assert_eq!(
                hexs(&v2.preimage().unwrap()),
                c.get("preimageHex").s().trim_start_matches("0x"),
                "{id} preimage"
            );
            assert_eq!(
                format_hex32(&v2.digest_v2().unwrap()),
                c.get("digest").s(),
                "{id} digest"
            );
            let want = match c.get("denyReason") {
                J::Null => None,
                J::S(s) => Some(s.as_str()),
                _ => panic!(),
            };
            assert_eq!(
                v2.reference_deny_reason(now, scale, &net),
                want,
                "{id} deny"
            );
            if let J::S(v1) = c.get_opt("v1Digest") {
                // v1 stays byte-identical and differs from v2.
                assert_eq!(format_hex32(&v2.base.digest().unwrap()), *v1, "{id} v1");
                assert_ne!(v1.as_str(), c.get("digest").s());
            }
        }
    }

    impl J {
        fn get_opt(&self, k: &str) -> &J {
            match self {
                J::O(m) => m.get(k).unwrap_or(&J::Null),
                _ => &J::Null,
            }
        }
    }

    #[test]
    fn invalid_typed_beneficiaries_are_rejected() {
        for bad in golden().get("invalidTypedBeneficiaries").a() {
            assert!(
                typed_beneficiary(&hex(bad.get("hex").s())).is_err(),
                "{}",
                bad.get("id").s()
            );
        }
        let mut leg = intent(golden().get("cases").a()[0].get("intent"))
            .legs
            .remove(0);
        leg.beneficiary = hex("0x02aa");
        assert!(legs_digest(&[leg]).is_err());
    }

    #[test]
    fn altered_fee_payee_route_or_leg_changes_digest() {
        let base = intent(golden().get("cases").a()[0].get("intent"));
        let d0 = base.digest_v2().unwrap();
        let mut muts: Vec<IntentV2> = vec![];
        let mut m = base.clone();
        m.provider_fee_ceiling += 1;
        muts.push(m);
        let mut m = base.clone();
        m.payee_version_digest[0] ^= 1;
        muts.push(m);
        let mut m = base.clone();
        m.base.route ^= 1;
        muts.push(m);
        let mut m = base.clone();
        m.route_config_revision += 1;
        muts.push(m);
        let mut m = base.clone();
        m.legs[0].value += 1;
        muts.push(m);
        let mut m = base.clone();
        m.legs.swap(0, 1);
        muts.push(m);
        for m in muts {
            assert_ne!(m.digest_v2().ok(), Some(d0));
        }
    }

    #[test]
    fn quote_leg_and_fee_denials_have_distinct_reasons_at_boundaries() {
        let base = intent(golden().get("cases").a()[0].get("intent"));
        let net = base.base.network_hash;
        let now = base.quote_valid_until - 10;
        let deny = |m: &IntentV2| m.reference_deny_reason(now, 6, &net);
        assert_eq!(deny(&base), None);
        // quote expiry boundary: now == valid_until ok, +1 stale (deadline moved out of the way)
        let mut m = base.clone();
        m.base.deadline = u64::MAX;
        assert_eq!(m.reference_deny_reason(m.quote_valid_until, 6, &net), None);
        assert_eq!(
            m.reference_deny_reason(m.quote_valid_until + 1, 6, &net),
            Some("STALE_QUOTE")
        );
        for (name, want, f) in [
            (
                "age zero",
                "QUOTE_AGE_EXCEEDED",
                Box::new(|m: &mut IntentV2| m.max_quote_age = 0) as Box<dyn Fn(&mut IntentV2)>,
            ),
            (
                "age > valid_until",
                "QUOTE_AGE_EXCEEDED",
                Box::new(|m| m.max_quote_age = m.quote_valid_until + 1),
            ),
            (
                "bps under",
                "LEG_BPS_SUM",
                Box::new(|m| m.legs[0].value -= 1),
            ),
            (
                "bps over",
                "LEG_BPS_SUM",
                Box::new(|m| m.legs[0].value += 1),
            ),
            (
                "zero leg",
                "ZERO_LEG_VALUE",
                Box::new(|m| m.legs[2].value = 0),
            ),
            (
                "negative leg",
                "ZERO_LEG_VALUE",
                Box::new(|m| m.legs[2].value = -1),
            ),
            (
                "evm kind on stellar net",
                "BENEFICIARY_NETWORK_MISMATCH",
                Box::new(|m| m.legs[1].beneficiary = vec![1; 21]),
            ),
            (
                "unknown net",
                "BENEFICIARY_NETWORK_MISMATCH",
                Box::new(|m| m.legs[1].network = "solana:x".into()),
            ),
            (
                "zero leg payee",
                "PAYEE_DIGEST_MISMATCH",
                Box::new(|m| m.legs[0].payee_version_digest = [0; 32]),
            ),
            (
                "zero top payee",
                "PAYEE_DIGEST_MISMATCH",
                Box::new(|m| m.payee_version_digest = [0; 32]),
            ),
            (
                "single leg payee differs",
                "PAYEE_DIGEST_MISMATCH",
                Box::new(|m| {
                    m.legs.truncate(1);
                    m.legs[0].value = 10_000;
                }),
            ),
            (
                "fixed over gross",
                "LEG_FIXED_EXCEEDS_GROSS",
                Box::new(|m| {
                    for l in &mut m.legs {
                        l.allocation_kind = AllocationKind::Fixed;
                    }
                    m.legs[0].value = m.base.gross;
                }),
            ),
            (
                "sponsor over ceiling",
                "FEE_CEILING_EXCEEDED",
                Box::new(|m| m.sponsor_ceiling -= 1),
            ),
            (
                "fees over fee_cap",
                "FEE_CEILING_EXCEEDED",
                Box::new(|m| m.base.fee_cap -= 1),
            ),
            (
                "sponsor bps > total",
                "FEE_BPS_EXCEEDED",
                Box::new(|m| m.sponsor_bps = m.total_fee_bps + 1),
            ),
            (
                "total bps too low",
                "FEE_BPS_EXCEEDED",
                Box::new(|m| m.total_fee_bps = 9),
            ),
            (
                "total bps > 10000",
                "FEE_BPS_EXCEEDED",
                Box::new(|m| m.total_fee_bps = 10_001),
            ),
        ] {
            let mut m = base.clone();
            f(&mut m);
            assert_eq!(deny(&m), Some(want), "{name}");
        }
    }

    #[test]
    fn signable_digest_rejects_unordered_legs() {
        let g = golden();
        let cases = g.get("cases").a();
        let mut ok = intent(cases[0].get("intent"));
        assert!(ok.signable_digest().is_err(), "multi-leg");
        ok.legs.truncate(1);
        assert!(ok.signable_digest().is_err(), "other payee");
        ok.legs[0].beneficiary = [&[1u8][..], &ok.base.beneficiary].concat();
        ok.legs[0].payee_version_digest = ok.payee_version_digest;
        ok.legs[0].network = "eip155:11155111".into();
        ok.legs[0].value = 10_000;
        assert_eq!(ok.signable_digest().unwrap(), ok.digest_v2().unwrap());
        let (now, net) = (ok.quote_valid_until, ok.base.network_hash);
        ok.base.deadline = now + 1;
        assert_eq!(ok.deny_reason(now, ok.dest_scale, &net), None);
        ok.legs.push(ok.legs[0].clone());
        ok.legs[1].position = 1;
        ok.legs[0].value = 5_000;
        ok.legs[1].value = 5_000;
        assert_eq!(ok.reference_deny_reason(now, ok.dest_scale, &net), None);
        assert_eq!(
            ok.deny_reason(now, ok.dest_scale, &net),
            Some("INVALID_REQUEST")
        );
        let bad = intent(
            cases
                .iter()
                .find(|c| c.get("id").s() == "altered-leg-order")
                .unwrap()
                .get("intent"),
        );
        assert!(bad.signable_digest().is_err());
    }

    #[test]
    fn dust_overflow_and_holes_are_rejected() {
        let base = intent(golden().get("cases").a()[0].get("intent"));
        let mut m = base.clone();
        m.provider_fee_ceiling = -1;
        assert!(m.digest_v2().is_err());
        let mut m = base.clone();
        m.requested_sponsor_fee = MAX_ATOMIC_I128 + 1;
        assert!(m.digest_v2().is_err());
        let mut m = base.clone();
        m.legs[2].position = 4; // hole at 2..4
        assert_eq!(
            m.reference_deny_reason(0, 6, &base.base.network_hash),
            Some("INVALID_REQUEST")
        );
        let mut m = base.clone();
        m.base.gross = i128::MAX;
        m.base.minimum = i128::MAX;
        m.provider_fee_ceiling = 1;
        assert_eq!(
            m.reference_deny_reason(0, 6, &base.base.network_hash),
            Some("INVALID_AMOUNT")
        );
    }
}
