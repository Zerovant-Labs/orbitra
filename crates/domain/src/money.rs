use core::fmt;
use orbitra_rail_common::{ErrorCode, RouteId};

/// Maximum canonical atomic integer value: 10^38 - 1.
pub const MAX_ATOMIC_U128: u128 = 99_999_999_999_999_999_999_999_999_999_999_999_999;

/// Maximum canonical atomic integer value as checked `i128`.
pub const MAX_ATOMIC_I128: i128 = 99_999_999_999_999_999_999_999_999_999_999_999_999;

/// Stellar-to-EVM 7-to-6 scaling factor.
pub const SEVEN_TO_SIX_FACTOR: u128 = 10;

/// Fee cushion multiplier (120 / 100 = +20%, rounded up).
pub const FEE_CUSHION_NUMERATOR: u64 = 120;
pub const FEE_CUSHION_DENOMINATOR: u64 = 100;

/// Errors returned by exact money, precision, and fee calculations.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MoneyError {
    InvalidAmount(&'static str),
    AmountUnrepresentable(&'static str),
    PolicyDenied(&'static str),
    UnsupportedRoute(&'static str),
}

impl MoneyError {
    pub const fn code(&self) -> ErrorCode {
        match self {
            Self::InvalidAmount(_) => ErrorCode::InvalidAmount,
            Self::AmountUnrepresentable(_) => ErrorCode::AmountUnrepresentable,
            Self::PolicyDenied(_) => ErrorCode::PolicyDenied,
            Self::UnsupportedRoute(_) => ErrorCode::UnsupportedRoute,
        }
    }

    pub const fn code_str(&self) -> &'static str {
        match self {
            Self::InvalidAmount(_) => "INVALID_AMOUNT",
            Self::AmountUnrepresentable(_) => "AMOUNT_UNREPRESENTABLE",
            Self::PolicyDenied(_) => "POLICY_DENIED",
            Self::UnsupportedRoute(_) => "UNSUPPORTED_ROUTE",
        }
    }

    pub const fn detail(&self) -> &'static str {
        match self {
            Self::InvalidAmount(msg)
            | Self::AmountUnrepresentable(msg)
            | Self::PolicyDenied(msg)
            | Self::UnsupportedRoute(msg) => msg,
        }
    }
}

impl fmt::Display for MoneyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code_str(), self.detail())
    }
}

impl std::error::Error for MoneyError {}

/// Pure-Rust unsigned 256-bit integer (little-endian 64-bit limbs) with checked arithmetic.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct U256 {
    limbs: [u64; 4],
}

impl U256 {
    pub const ZERO: Self = Self { limbs: [0; 4] };
    pub const ONE: Self = Self {
        limbs: [1, 0, 0, 0],
    };
    pub const MAX: Self = Self {
        limbs: [u64::MAX; 4],
    };

    pub const fn from_u64(v: u64) -> Self {
        Self {
            limbs: [v, 0, 0, 0],
        }
    }

    pub const fn from_u128(v: u128) -> Self {
        Self {
            limbs: [v as u64, (v >> 64) as u64, 0, 0],
        }
    }

    pub const fn from_limbs(limbs: [u64; 4]) -> Self {
        Self { limbs }
    }

    pub const fn limbs(&self) -> [u64; 4] {
        self.limbs
    }

    pub fn from_be_bytes(bytes: [u8; 32]) -> Self {
        let mut limbs = [0u64; 4];
        for (i, limb) in limbs.iter_mut().enumerate() {
            let start = (3 - i) * 8;
            let mut chunk = [0u8; 8];
            chunk.copy_from_slice(&bytes[start..start + 8]);
            *limb = u64::from_be_bytes(chunk);
        }
        Self { limbs }
    }

    pub fn to_be_bytes(&self) -> [u8; 32] {
        let mut out = [0u8; 32];
        for (i, &limb) in self.limbs.iter().enumerate() {
            let start = (3 - i) * 8;
            out[start..start + 8].copy_from_slice(&limb.to_be_bytes());
        }
        out
    }

    pub const fn is_zero(&self) -> bool {
        self.limbs[0] == 0 && self.limbs[1] == 0 && self.limbs[2] == 0 && self.limbs[3] == 0
    }

    pub fn try_into_u64(self) -> Result<u64, MoneyError> {
        if self.limbs[1] != 0 || self.limbs[2] != 0 || self.limbs[3] != 0 {
            return Err(MoneyError::InvalidAmount("U256 exceeds u64"));
        }
        Ok(self.limbs[0])
    }

    pub fn try_into_u128(self) -> Result<u128, MoneyError> {
        if self.limbs[2] != 0 || self.limbs[3] != 0 {
            return Err(MoneyError::InvalidAmount("U256 exceeds u128"));
        }
        Ok((self.limbs[0] as u128) | ((self.limbs[1] as u128) << 64))
    }

    pub fn try_into_i128(self) -> Result<i128, MoneyError> {
        let val = self.try_into_u128()?;
        i128::try_from(val).map_err(|_| MoneyError::InvalidAmount("U256 exceeds i128"))
    }

    pub fn checked_add(self, rhs: Self) -> Result<Self, MoneyError> {
        let mut out = [0u64; 4];
        let mut carry = 0u128;
        for i in 0..4 {
            let sum = (self.limbs[i] as u128) + (rhs.limbs[i] as u128) + carry;
            out[i] = sum as u64;
            carry = sum >> 64;
        }
        if carry != 0 {
            return Err(MoneyError::InvalidAmount("U256 addition overflow"));
        }
        Ok(Self { limbs: out })
    }

    pub fn checked_sub(self, rhs: Self) -> Result<Self, MoneyError> {
        if self < rhs {
            return Err(MoneyError::InvalidAmount("U256 subtraction underflow"));
        }
        let mut out = [0u64; 4];
        let mut borrow = 0u128;
        for i in 0..4 {
            let lhs_i = self.limbs[i] as u128;
            let rhs_i = (rhs.limbs[i] as u128) + borrow;
            if lhs_i >= rhs_i {
                out[i] = (lhs_i - rhs_i) as u64;
                borrow = 0;
            } else {
                out[i] = ((1u128 << 64) + lhs_i - rhs_i) as u64;
                borrow = 1;
            }
        }
        Ok(Self { limbs: out })
    }

    pub fn checked_mul(self, rhs: Self) -> Result<Self, MoneyError> {
        let prod = self.widening_mul(rhs);
        if prod[4] != 0 || prod[5] != 0 || prod[6] != 0 || prod[7] != 0 {
            return Err(MoneyError::InvalidAmount("U256 multiplication overflow"));
        }
        Ok(Self {
            limbs: [prod[0], prod[1], prod[2], prod[3]],
        })
    }

    pub fn checked_div_rem(self, rhs: Self) -> Result<(Self, Self), MoneyError> {
        if rhs.is_zero() {
            return Err(MoneyError::InvalidAmount("division by zero"));
        }
        let mut quotient = Self::ZERO;
        let mut rem = Self::ZERO;
        for bit in (0..256).rev() {
            rem = rem.shl1_unchecked();
            if self.bit(bit) {
                rem.limbs[0] |= 1;
            }
            if rem >= rhs {
                rem = rem.checked_sub(rhs)?;
                quotient.set_bit(bit);
            }
        }
        Ok((quotient, rem))
    }

    pub fn checked_div(self, rhs: Self) -> Result<Self, MoneyError> {
        Ok(self.checked_div_rem(rhs)?.0)
    }

    pub fn checked_rem(self, rhs: Self) -> Result<Self, MoneyError> {
        Ok(self.checked_div_rem(rhs)?.1)
    }

    pub fn checked_ceil_div(self, rhs: Self) -> Result<Self, MoneyError> {
        let (q, r) = self.checked_div_rem(rhs)?;
        if r.is_zero() {
            Ok(q)
        } else {
            q.checked_add(Self::ONE)
        }
    }

    /// Computes `ceil((self * mul) / denom)` using exact 512-bit intermediate arithmetic.
    pub fn checked_mul_div_ceil(self, mul: Self, denom: Self) -> Result<Self, MoneyError> {
        if denom.is_zero() {
            return Err(MoneyError::InvalidAmount("division by zero"));
        }
        let wide = self.widening_mul(mul);
        let (q_wide, r_wide) = div_rem_512_by_256(wide, denom);
        if q_wide[4] != 0 || q_wide[5] != 0 || q_wide[6] != 0 || q_wide[7] != 0 {
            return Err(MoneyError::InvalidAmount("U256 mul_div_ceil overflow"));
        }
        let q = Self {
            limbs: [q_wide[0], q_wide[1], q_wide[2], q_wide[3]],
        };
        if r_wide.is_zero() {
            Ok(q)
        } else {
            q.checked_add(Self::ONE)
        }
    }

    fn widening_mul(self, rhs: Self) -> [u64; 8] {
        let mut out = [0u64; 8];
        for i in 0..4 {
            let mut carry = 0u128;
            for j in 0..4 {
                let prod =
                    (self.limbs[i] as u128) * (rhs.limbs[j] as u128) + (out[i + j] as u128) + carry;
                out[i + j] = prod as u64;
                carry = prod >> 64;
            }
            out[i + 4] = carry as u64;
        }
        out
    }

    fn shl1_unchecked(self) -> Self {
        Self {
            limbs: [
                self.limbs[0] << 1,
                (self.limbs[1] << 1) | (self.limbs[0] >> 63),
                (self.limbs[2] << 1) | (self.limbs[1] >> 63),
                (self.limbs[3] << 1) | (self.limbs[2] >> 63),
            ],
        }
    }

    fn bit(&self, idx: usize) -> bool {
        let word = idx / 64;
        let offset = idx % 64;
        ((self.limbs[word] >> offset) & 1) == 1
    }

    fn set_bit(&mut self, idx: usize) {
        let word = idx / 64;
        let offset = idx % 64;
        self.limbs[word] |= 1u64 << offset;
    }
}

impl Ord for U256 {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        for i in (0..4).rev() {
            match self.limbs[i].cmp(&other.limbs[i]) {
                core::cmp::Ordering::Equal => continue,
                ord => return ord,
            }
        }
        core::cmp::Ordering::Equal
    }
}

impl PartialOrd for U256 {
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

fn div_rem_512_by_256(num: [u64; 8], denom: U256) -> ([u64; 8], U256) {
    let mut quotient = [0u64; 8];
    let mut rem = [0u64; 5]; // 5 limbs to hold shifted remainder before subtracting 256-bit denom
    let d = [
        denom.limbs[0],
        denom.limbs[1],
        denom.limbs[2],
        denom.limbs[3],
        0,
    ];
    for bit in (0..512).rev() {
        // rem <<= 1
        for k in (1..5).rev() {
            rem[k] = (rem[k] << 1) | (rem[k - 1] >> 63);
        }
        rem[0] <<= 1;
        if ((num[bit / 64] >> (bit % 64)) & 1) == 1 {
            rem[0] |= 1;
        }
        if ge_320(rem, d) {
            rem = sub_320(rem, d);
            quotient[bit / 64] |= 1u64 << (bit % 64);
        }
    }
    (quotient, U256::from_limbs([rem[0], rem[1], rem[2], rem[3]]))
}

fn ge_320(a: [u64; 5], b: [u64; 5]) -> bool {
    for i in (0..5).rev() {
        if a[i] != b[i] {
            return a[i] > b[i];
        }
    }
    true
}

fn sub_320(a: [u64; 5], b: [u64; 5]) -> [u64; 5] {
    let mut out = [0u64; 5];
    let mut borrow = 0u128;
    for i in 0..5 {
        let lhs = a[i] as u128;
        let rhs = (b[i] as u128) + borrow;
        if lhs >= rhs {
            out[i] = (lhs - rhs) as u64;
            borrow = 0;
        } else {
            out[i] = ((1u128 << 64) + lhs - rhs) as u64;
            borrow = 1;
        }
    }
    out
}

/// Canonical atomic integer amount in `[0, 10^38 - 1]`.
#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub struct Amount(u128);

impl Amount {
    pub const ZERO: Self = Self(0);
    pub const MAX: Self = Self(MAX_ATOMIC_U128);

    /// Validates canonical atomic integer grammar `^(0|[1-9][0-9]{0,37})$`.
    pub fn checked(input: &str) -> Result<Self, MoneyError> {
        let bytes = input.as_bytes();
        if bytes.is_empty() || bytes.len() > 38 {
            return Err(MoneyError::InvalidAmount(
                "amount string must be 1 to 38 digits",
            ));
        }
        if bytes == b"0" {
            return Ok(Self(0));
        }
        if bytes[0] < b'1' || bytes[0] > b'9' {
            return Err(MoneyError::InvalidAmount(
                "amount cannot have leading zeroes, signs, or non-digits",
            ));
        }
        let mut acc: u128 = 0;
        for &b in bytes {
            if !b.is_ascii_digit() {
                return Err(MoneyError::InvalidAmount(
                    "amount must contain ASCII decimal digits only",
                ));
            }
            let d = (b - b'0') as u128;
            acc = acc
                .checked_mul(10)
                .and_then(|v| v.checked_add(d))
                .ok_or(MoneyError::InvalidAmount("amount arithmetic overflow"))?;
        }
        if acc > MAX_ATOMIC_U128 {
            return Err(MoneyError::InvalidAmount("amount exceeds 10^38 - 1"));
        }
        Ok(Self(acc))
    }

    /// Validates canonical atomic integer string and requires strictly positive (`> 0`).
    pub fn checked_positive(input: &str) -> Result<Self, MoneyError> {
        let amt = Self::checked(input)?;
        if amt.0 == 0 {
            return Err(MoneyError::InvalidAmount("debit amount must be positive"));
        }
        Ok(amt)
    }

    pub fn from_u128(val: u128) -> Result<Self, MoneyError> {
        if val > MAX_ATOMIC_U128 {
            return Err(MoneyError::InvalidAmount("amount exceeds 10^38 - 1"));
        }
        Ok(Self(val))
    }

    pub fn from_i128(val: i128) -> Result<Self, MoneyError> {
        if val < 0 {
            return Err(MoneyError::InvalidAmount("amount cannot be negative"));
        }
        if val > MAX_ATOMIC_I128 {
            return Err(MoneyError::InvalidAmount("amount exceeds 10^38 - 1"));
        }
        Ok(Self(val as u128))
    }

    pub fn from_i128_positive(val: i128) -> Result<Self, MoneyError> {
        let amt = Self::from_i128(val)?;
        if amt.0 == 0 {
            return Err(MoneyError::InvalidAmount("amount must be positive"));
        }
        Ok(amt)
    }

    /// Validates an EVM `uint256` before narrowing to canonical `Amount` (`<= 10^38 - 1 <= i128::MAX`).
    pub fn from_u256(val: U256) -> Result<Self, MoneyError> {
        let narrowed = val.try_into_i128()?;
        Self::from_i128(narrowed)
    }

    pub const fn as_u128(self) -> u128 {
        self.0
    }

    pub const fn as_i128(self) -> i128 {
        self.0 as i128
    }

    pub const fn as_u256(self) -> U256 {
        U256::from_u128(self.0)
    }

    pub const fn is_zero(self) -> bool {
        self.0 == 0
    }

    pub fn to_canonical_string(self) -> String {
        self.0.to_string()
    }

    pub fn checked_add(self, rhs: Self) -> Result<Self, MoneyError> {
        let sum = self
            .0
            .checked_add(rhs.0)
            .ok_or(MoneyError::InvalidAmount("amount addition overflow"))?;
        Self::from_u128(sum)
    }

    pub fn checked_sub(self, rhs: Self) -> Result<Self, MoneyError> {
        let diff = self
            .0
            .checked_sub(rhs.0)
            .ok_or(MoneyError::InvalidAmount("amount subtraction underflow"))?;
        Ok(Self(diff))
    }

    pub fn checked_mul(self, rhs: Self) -> Result<Self, MoneyError> {
        let prod = self
            .0
            .checked_mul(rhs.0)
            .ok_or(MoneyError::InvalidAmount("amount multiplication overflow"))?;
        Self::from_u128(prod)
    }

    pub fn checked_div(self, rhs: Self) -> Result<Self, MoneyError> {
        if rhs.0 == 0 {
            return Err(MoneyError::InvalidAmount("division by zero"));
        }
        Ok(Self(self.0 / rhs.0))
    }

    pub fn checked_ceil_div(self, rhs: Self) -> Result<Self, MoneyError> {
        if rhs.0 == 0 {
            return Err(MoneyError::InvalidAmount("division by zero"));
        }
        let q = self.0 / rhs.0;
        let r = self.0 % rhs.0;
        let out = if r == 0 {
            q
        } else {
            q.checked_add(1)
                .ok_or(MoneyError::InvalidAmount("ceil division overflow"))?
        };
        Self::from_u128(out)
    }

    pub fn checked_mul_div_ceil(self, mul: Amount, denom: Amount) -> Result<Self, MoneyError> {
        let res = self
            .as_u256()
            .checked_mul_div_ceil(mul.as_u256(), denom.as_u256())?;
        Self::from_u256(res)
    }
}

impl fmt::Display for Amount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Parses a display decimal string with at most `decimals` fractional digits and zero rounding.
pub fn parse_decimal_to_atomic(input: &str, decimals: u32) -> Result<Amount, MoneyError> {
    if input.is_empty() {
        return Err(MoneyError::InvalidAmount("empty decimal amount"));
    }
    if input.contains(['e', 'E', '+', '-', ',', '_', ' ']) {
        return Err(MoneyError::InvalidAmount(
            "decimal amount contains disallowed sign, exponent, or separator",
        ));
    }

    let mut parts = input.split('.');
    let int_part = parts.next().unwrap_or("");
    let frac_part = parts.next();
    if parts.next().is_some() {
        return Err(MoneyError::InvalidAmount("multiple decimal points"));
    }

    if int_part.is_empty()
        || !int_part.bytes().all(|b| b.is_ascii_digit())
        || (int_part.len() > 1 && int_part.starts_with('0'))
    {
        return Err(MoneyError::InvalidAmount("invalid integer part in decimal"));
    }

    let scale = 10u128
        .checked_pow(decimals)
        .ok_or(MoneyError::InvalidAmount("unsupported decimal precision"))?;

    let int_val = int_part
        .parse::<u128>()
        .map_err(|_| MoneyError::InvalidAmount("decimal integer part overflow"))?;
    let mut total = int_val
        .checked_mul(scale)
        .ok_or(MoneyError::InvalidAmount("decimal scaling overflow"))?;

    if let Some(frac) = frac_part {
        if frac.is_empty() || !frac.bytes().all(|b| b.is_ascii_digit()) {
            return Err(MoneyError::InvalidAmount(
                "invalid fractional part in decimal",
            ));
        }
        if frac.len() > decimals as usize {
            return Err(MoneyError::InvalidAmount(
                "fractional digits exceed asset precision",
            ));
        }
        let frac_val = frac
            .parse::<u128>()
            .map_err(|_| MoneyError::InvalidAmount("fractional part overflow"))?;
        let pad_pow = decimals as usize - frac.len();
        let pad = 10u128
            .checked_pow(pad_pow as u32)
            .ok_or(MoneyError::InvalidAmount("fractional scaling overflow"))?;
        let scaled_frac = frac_val
            .checked_mul(pad)
            .ok_or(MoneyError::InvalidAmount("fractional scaling overflow"))?;
        total = total
            .checked_add(scaled_frac)
            .ok_or(MoneyError::InvalidAmount("decimal total overflow"))?;
    }

    Amount::from_u128(total)
}

/// Converts 7-decimal Stellar atomic units to 6-decimal message/EVM units, rejecting 7th-digit dust.
pub fn seven_to_six_outbound(local_7: Amount) -> Result<Amount, MoneyError> {
    if !local_7.as_u128().is_multiple_of(SEVEN_TO_SIX_FACTOR) {
        return Err(MoneyError::AmountUnrepresentable(
            "seventh-digit dust rejected on 7-to-6 route",
        ));
    }
    Ok(Amount(local_7.as_u128() / SEVEN_TO_SIX_FACTOR))
}

/// Converts 6-decimal message/EVM atomic units to 7-decimal Stellar units by exact `* 10`.
pub fn six_to_seven_inbound(msg_6: Amount) -> Result<Amount, MoneyError> {
    let scaled = msg_6
        .as_u128()
        .checked_mul(SEVEN_TO_SIX_FACTOR)
        .ok_or(MoneyError::InvalidAmount("6-to-7 scaling overflow"))?;
    Amount::from_u128(scaled)
}

/// Converts 7-decimal Stellar OFT amount into 6-decimal shared units (`<= 2^64 - 1`).
pub fn oft_shared_amount(local_7: Amount) -> Result<u64, MoneyError> {
    let shared = seven_to_six_outbound(local_7)?;
    u64::try_from(shared.as_u128())
        .map_err(|_| MoneyError::InvalidAmount("OFT shared amount exceeds 2^64 - 1"))
}

/// Validates and scales positive `gross` source amount into destination atomic units for `route`.
pub fn scale_route_gross(route: &RouteId, gross: Amount) -> Result<Amount, MoneyError> {
    if gross.is_zero() {
        return Err(MoneyError::InvalidAmount("gross must be strictly positive"));
    }
    match route {
        RouteId::CctpStellarSepoliaUsdcV1 => seven_to_six_outbound(gross),
        RouteId::CctpSepoliaStellarUsdcV1 => six_to_seven_inbound(gross),
        RouteId::OftStellarSepoliaOrblzV1 => {
            let shared = oft_shared_amount(gross)?;
            Ok(Amount(shared as u128))
        }
        RouteId::ItsStellarSepoliaOrbaxV1 => Ok(gross),
    }
}

/// Computes CCTP fee ceiling `min(policy_fee_cap, ceil(quote_fee * 120 / 100))` in local 7-decimal units.
pub fn cctp_fee_ceiling_local(
    quote_fee_msg: Amount,
    policy_fee_cap_local: Amount,
) -> Result<Amount, MoneyError> {
    let policy_max_msg = seven_to_six_outbound(policy_fee_cap_local)?;
    let cushioned_msg_u256 = quote_fee_msg.as_u256().checked_mul_div_ceil(
        U256::from_u64(FEE_CUSHION_NUMERATOR),
        U256::from_u64(FEE_CUSHION_DENOMINATOR),
    )?;
    let cushioned_msg = Amount::from_u256(cushioned_msg_u256)?;
    let ceiling_msg = policy_max_msg.min(cushioned_msg);
    six_to_seven_inbound(ceiling_msg)
}

/// Validates outbound CCTP economic bounds and returns guaranteed net in 6-decimal destination units.
pub fn validate_cctp_quote_economics(
    gross_local: Amount,
    required_fee_msg: Amount,
    fee_cap_local: Amount,
    signed_minimum_dest: Amount,
    policy_fee_cap_local: Amount,
    policy_minimum_dest: Amount,
) -> Result<Amount, MoneyError> {
    if gross_local.is_zero() {
        return Err(MoneyError::InvalidAmount("gross must be positive"));
    }
    if signed_minimum_dest.is_zero() || policy_minimum_dest.is_zero() {
        return Err(MoneyError::InvalidAmount("minimum must be positive"));
    }

    let gross_msg = seven_to_six_outbound(gross_local)?;
    let fee_cap_msg = seven_to_six_outbound(fee_cap_local)?;
    let policy_fee_cap_msg = seven_to_six_outbound(policy_fee_cap_local)?;

    if fee_cap_msg > policy_fee_cap_msg {
        return Err(MoneyError::PolicyDenied(
            "fee cap exceeds policy maximum fee ceiling",
        ));
    }
    if fee_cap_msg < required_fee_msg {
        return Err(MoneyError::PolicyDenied(
            "fee cap is below current required provider fee",
        ));
    }
    if fee_cap_msg >= gross_msg {
        return Err(MoneyError::PolicyDenied(
            "fee cap must be strictly less than gross",
        ));
    }

    let guaranteed_net_dest = gross_msg.checked_sub(fee_cap_msg)?;
    if signed_minimum_dest < policy_minimum_dest {
        return Err(MoneyError::PolicyDenied(
            "signed minimum is below policy minimum floor",
        ));
    }
    if guaranteed_net_dest < signed_minimum_dest {
        return Err(MoneyError::PolicyDenied(
            "guaranteed net after fee cap is below signed minimum",
        ));
    }

    Ok(guaranteed_net_dest)
}

/// Computes native gas fee ceiling `min(policy_native_cap, remaining_batch_cap, ceil(native_quote * 120 / 100))`.
pub fn native_fee_ceiling(
    native_quote: Amount,
    policy_native_cap: Amount,
    remaining_batch_cap: Amount,
) -> Result<Amount, MoneyError> {
    let cushioned_u256 = native_quote.as_u256().checked_mul_div_ceil(
        U256::from_u64(FEE_CUSHION_NUMERATOR),
        U256::from_u64(FEE_CUSHION_DENOMINATOR),
    )?;
    let cushioned = Amount::from_u256(cushioned_u256)?;
    Ok(cushioned.min(policy_native_cap).min(remaining_batch_cap))
}

/// Computes EVM worst-case native fee `gasLimit * maxFeePerGas + value` in checked 256-bit arithmetic.
pub fn evm_worst_case_fee(
    gas_limit: U256,
    max_fee_per_gas: U256,
    value: U256,
) -> Result<Amount, MoneyError> {
    let total = gas_limit.checked_mul(max_fee_per_gas)?.checked_add(value)?;
    Amount::from_u256(total)
}

/// Splits `total` across legs by basis points (must sum to 10000, 1..=5 legs, none zero).
/// Floors each leg, then gives the leftover atoms one each to the largest remainders,
/// ties to the earliest leg, so parts always sum to `total`.
pub fn split_largest_remainder(total: Amount, bps: &[u16]) -> Result<Vec<Amount>, MoneyError> {
    if bps.is_empty() || bps.len() > 5 {
        return Err(MoneyError::InvalidAmount("leg count must be 1 to 5"));
    }
    if bps.contains(&0) || bps.iter().map(|b| u32::from(*b)).sum::<u32>() != 10_000 {
        return Err(MoneyError::InvalidAmount(
            "leg bps must be non-zero and sum to 10000",
        ));
    }
    let denom = U256::from_u64(10_000);
    let mut parts = Vec::with_capacity(bps.len());
    let mut rems = Vec::with_capacity(bps.len());
    let mut floor_sum: u128 = 0;
    for b in bps {
        let scaled = total.as_u256().checked_mul(U256::from_u64(u64::from(*b)))?;
        let (q, r) = scaled.checked_div_rem(denom)?;
        let q = Amount::from_u256(q)?.as_u128();
        floor_sum = floor_sum
            .checked_add(q)
            .ok_or(MoneyError::InvalidAmount("split sum overflow"))?;
        parts.push(q);
        rems.push(r.limbs()[0]);
    }
    let leftover = total
        .as_u128()
        .checked_sub(floor_sum)
        .ok_or(MoneyError::InvalidAmount("split floors exceed total"))?;
    let mut order: Vec<usize> = (0..bps.len()).collect();
    order.sort_by(|a, b| rems[*b].cmp(&rems[*a]).then(a.cmp(b)));
    for i in order.into_iter().take(leftover as usize) {
        parts[i] += 1;
    }
    parts.into_iter().map(Amount::from_u128).collect()
}

#[cfg(test)]
mod set15_tests {
    use super::*;

    fn amt(v: u128) -> Amount {
        Amount::from_u128(v).unwrap()
    }
    fn split(total: u128, bps: &[u16]) -> Vec<u128> {
        split_largest_remainder(amt(total), bps)
            .unwrap()
            .into_iter()
            .map(Amount::as_u128)
            .collect()
    }

    #[test]
    fn set15_seven_to_six_conversion_and_dust() {
        assert_eq!(
            seven_to_six_outbound(amt(10_000_000)).unwrap().as_u128(),
            1_000_000
        );
        assert!(matches!(
            seven_to_six_outbound(amt(10_000_001)),
            Err(MoneyError::AmountUnrepresentable(_))
        ));
        assert_eq!(
            six_to_seven_inbound(amt(1_000_000)).unwrap().as_u128(),
            10_000_000
        );
    }

    #[test]
    fn set15_eleven_atoms_fifty_fifty_is_six_and_five() {
        assert_eq!(split(11, &[5000, 5000]), vec![6, 5]);
    }

    #[test]
    fn set15_split_5_4_fixture_is_exact() {
        assert_eq!(
            split(9_990_000_000, &[6000, 3000, 1000]),
            vec![5_994_000_000, 2_997_000_000, 999_000_000]
        );
    }

    #[test]
    fn set15_remainders_go_to_largest_then_earliest() {
        // 10 atoms at 3333/3333/3334: floors 3,3,3 rem 3330,3330,3340 -> leftover 1 to leg 2
        assert_eq!(split(10, &[3333, 3333, 3334]), vec![3, 3, 4]);
        // equal remainders: earliest wins
        assert_eq!(split(1, &[5000, 5000]), vec![1, 0]);
        for total in [0u128, 1, 7, 11, 99, 12_345] {
            assert_eq!(
                split(total, &[2500, 2500, 2500, 2500]).iter().sum::<u128>(),
                total
            );
        }
    }

    #[test]
    fn set15_rejects_bad_weights_and_overflow() {
        for bad in [&[][..], &[5000, 4999], &[10_001], &[0, 10_000], &[2000; 6]] {
            assert!(split_largest_remainder(amt(11), bad).is_err());
        }
        let max = Amount::from_u128(MAX_ATOMIC_U128).unwrap();
        let parts = split_largest_remainder(max, &[5000, 5000]).unwrap();
        let sum: u128 = parts.iter().map(|a| a.as_u128()).sum();
        assert_eq!(sum, MAX_ATOMIC_U128);
    }
}
