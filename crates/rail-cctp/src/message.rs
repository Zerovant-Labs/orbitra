use std::fmt;

pub const STELLAR_TESTNET_DOMAIN: u32 = 27;
pub const SEPOLIA_DOMAIN: u32 = 0;
pub const SEPOLIA_CHAIN_ID: u64 = 11_155_111;
pub const STANDARD_MIN_FINALITY_THRESHOLD: u32 = 2000;

pub const CCTP_V2_MESSAGE_VERSION: u32 = 1;
pub const CCTP_V2_BURN_BODY_VERSION: u32 = 1;
pub const CCTP_V2_HEADER_LEN: usize = 148;
pub const CCTP_V2_BURN_BODY_MIN_LEN: usize = 228;

pub const ORB1_HOOK_MAGIC: &[u8; 4] = b"ORB1";
pub const ORB1_HOOK_LEN: usize = 92;

pub const C1_HOOK_LEN: usize = 88;
pub const C1_HOOK_VERSION: u32 = 0;
pub const C1_HOOK_RECIPIENT_LEN: u32 = 56;

pub const STELLAR_TESTNET_PASSPHRASE: &str = "Test SDF Network ; September 2015";
pub const STELLAR_USDC_ASSET_ID: &str =
    "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5";
pub const STELLAR_USDC_ISSUER: &str = "GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5";
pub const STELLAR_USDC_SAC: &str = "CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA";
pub const SEPOLIA_USDC_ASSET_ID: &str =
    "eip155:11155111/erc20/0x1c7d4b196cb0c7b01d743fbc6116a902379c7238";
pub const SEPOLIA_USDC_ERC20: &str = "0x1c7d4b196cb0c7b01d743fbc6116a902379c7238";

pub const STELLAR_NATIVE_ASSET_ID: &str = "stellar:testnet/native/XLM";
pub const SEPOLIA_NATIVE_ASSET_ID: &str = "eip155:11155111/native/ETH";

pub const STELLAR_MESSENGER: &str = "CDNG7HXAPBWICI2E3AUBP3YZWZELJLYSB6F5CC7WLDTLTHVM74SLRTHP";
pub const STELLAR_TRANSMITTER: &str = "CBJ6MTCKKZG73PMDZCJMSFRD7DQEMI4FKDH7CGDSV4W6FHCRBCQAVVJY";
pub const STELLAR_FORWARDER: &str = "CA66Q2WFBND6V4UEB7RD4SAXSVIWMD6RA4X3U32ELVFGXV5PJK4T4VSZ";

pub const SEPOLIA_MESSENGER: &str = "0x8fe6b999dc680ccfdd5bf7eb0974218be2542daa";
pub const SEPOLIA_TRANSMITTER: &str = "0xe737e5cebeeba77efe34d4aa090756590b1ce275";

pub const OUTBOUND_MIN_ATOMIC_STELLAR: i128 = 10;
pub const OUTBOUND_MAX_ATOMIC_STELLAR: i128 = 20_000_000;
pub const INBOUND_MIN_ATOMIC_SEPOLIA: i128 = 1;
pub const INBOUND_MAX_ATOMIC_SEPOLIA: i128 = 3_000_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StellarAddressKind {
    Account,
    Contract,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CctpError {
    MessageTooShort,
    BodyTooShort,
    UnsupportedMessageVersion(u32),
    UnsupportedBodyVersion(u32),
    DomainSwap {
        source: u32,
        destination: u32,
    },
    InvalidDomain {
        source: u32,
        destination: u32,
    },
    InsufficientFinality {
        threshold: u32,
        minimum: u32,
    },
    AmountOverflow,
    NonPositiveAmount,
    SeventhDigitDust(i128),
    AmountOutOfRange {
        amount: i128,
        min: i128,
        max: i128,
    },
    FeeExceedsMaxFee {
        fee_executed: u64,
        max_fee: u64,
    },
    FeeExceedsGross {
        fee: u64,
        gross: u64,
    },
    NetBelowMinimum {
        net: u128,
        minimum: u128,
    },
    FeeBelowRequired {
        provided: u64,
        required: u64,
    },
    WrongMessenger {
        expected: [u8; 32],
        actual: [u8; 32],
    },
    WrongDestinationCaller {
        expected: [u8; 32],
        actual: [u8; 32],
    },
    WrongMintRecipient {
        expected: [u8; 32],
        actual: [u8; 32],
    },
    WrongBurnToken {
        expected: [u8; 32],
        actual: [u8; 32],
    },
    WrongMessageSender {
        expected: [u8; 32],
        actual: [u8; 32],
    },
    InvalidHookLength {
        expected: usize,
        actual: usize,
    },
    InvalidHookMagic,
    InvalidHookVersion(u32),
    InvalidHookPadding,
    ZeroHookField(&'static str),
    InvalidStrKey(&'static str),
    InvalidAddress(&'static str),
    UnsupportedRoute,
    UnsupportedAction,
    UnsupportedAsset,
    InvalidAmountFormat,
    StaleQuote,
    WrongChainId(u64),
    NonZeroHandler,
    InvalidHex,
    InvalidProof(&'static str),
    SecondBurn,
}

impl fmt::Display for CctpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MessageTooShort => write!(f, "CCTP V2 message shorter than 148 bytes"),
            Self::BodyTooShort => write!(f, "CCTP V2 burn body shorter than 228 bytes"),
            Self::UnsupportedMessageVersion(v) => {
                write!(f, "unsupported CCTP V2 message version {v}")
            }
            Self::UnsupportedBodyVersion(v) => {
                write!(f, "unsupported CCTP V2 burn body version {v}")
            }
            Self::DomainSwap {
                source,
                destination,
            } => {
                write!(
                    f,
                    "swapped or identical domains: source={source}, destination={destination}"
                )
            }
            Self::InvalidDomain {
                source,
                destination,
            } => {
                write!(
                    f,
                    "invalid CCTP domains: source={source}, destination={destination}"
                )
            }
            Self::InsufficientFinality { threshold, minimum } => {
                write!(f, "finality threshold {threshold} below minimum {minimum}")
            }
            Self::AmountOverflow => write!(f, "CCTP amount overflows supported width"),
            Self::NonPositiveAmount => write!(f, "CCTP transfer amount must be positive"),
            Self::SeventhDigitDust(v) => write!(f, "7th-digit Stellar dust is not allowed: {v}"),
            Self::AmountOutOfRange { amount, min, max } => {
                write!(f, "amount {amount} outside allowed range [{min}, {max}]")
            }
            Self::FeeExceedsMaxFee {
                fee_executed,
                max_fee,
            } => {
                write!(f, "executed fee {fee_executed} exceeds max fee {max_fee}")
            }
            Self::FeeExceedsGross { fee, gross } => {
                write!(f, "fee {fee} must be strictly less than gross {gross}")
            }
            Self::NetBelowMinimum { net, minimum } => {
                write!(f, "net amount {net} is below signed minimum {minimum}")
            }
            Self::FeeBelowRequired { provided, required } => {
                write!(f, "fee cap {provided} below required fee {required}")
            }
            Self::WrongMessenger { .. } => write!(f, "CCTP messenger address mismatch"),
            Self::WrongDestinationCaller { .. } => write!(f, "CCTP destinationCaller mismatch"),
            Self::WrongMintRecipient { .. } => write!(f, "CCTP mintRecipient mismatch"),
            Self::WrongBurnToken { .. } => write!(f, "CCTP burnToken mismatch"),
            Self::WrongMessageSender { .. } => write!(f, "CCTP messageSender mismatch"),
            Self::InvalidHookLength { expected, actual } => {
                write!(
                    f,
                    "invalid CCTP hook length: expected {expected}, got {actual}"
                )
            }
            Self::InvalidHookMagic => write!(f, "invalid ORB1 hook magic prefix"),
            Self::InvalidHookVersion(v) => write!(f, "invalid C1 hook version {v}"),
            Self::InvalidHookPadding => write!(f, "C1 hook zero prefix padding is non-zero"),
            Self::ZeroHookField(name) => write!(f, "hook field {name} must not be zero"),
            Self::InvalidStrKey(msg) => write!(f, "invalid Stellar StrKey: {msg}"),
            Self::InvalidAddress(msg) => write!(f, "invalid address: {msg}"),
            Self::UnsupportedRoute => write!(f, "unsupported CCTP route"),
            Self::UnsupportedAction => write!(f, "unsupported action for CCTP route"),
            Self::UnsupportedAsset => write!(f, "unsupported asset for CCTP route"),
            Self::InvalidAmountFormat => write!(f, "invalid canonical atomic amount string"),
            Self::StaleQuote => write!(f, "quote or deadline is stale or expired"),
            Self::WrongChainId(id) => write!(f, "unexpected destination chain ID {id}"),
            Self::NonZeroHandler => write!(f, "expected zero handler for transfer-only operation"),
            Self::InvalidHex => write!(f, "invalid hexadecimal string"),
            Self::InvalidProof(msg) => write!(f, "invalid CCTP proof: {msg}"),
            Self::SecondBurn => write!(f, "burn already submitted or unknown for this intent"),
        }
    }
}

impl std::error::Error for CctpError {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CctpV2Message {
    pub version: u32,
    pub source_domain: u32,
    pub destination_domain: u32,
    pub nonce: [u8; 32],
    pub sender: [u8; 32],
    pub recipient: [u8; 32],
    pub destination_caller: [u8; 32],
    pub min_finality_threshold: u32,
    pub finality_threshold_executed: u32,
    pub message_body: Vec<u8>,
    pub body: BurnBody,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BurnBody {
    pub version: u32,
    pub burn_token: [u8; 32],
    pub mint_recipient: [u8; 32],
    pub amount: u64,
    pub message_sender: [u8; 32],
    pub max_fee: u64,
    pub fee_executed: u64,
    pub expiration_block: u128,
    pub hook_data: Vec<u8>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Orb1Hook {
    pub digest: [u8; 32],
    pub beneficiary: [u8; 20],
    pub reference_deposit: [u8; 20],
    pub minimum: u128,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct C1InboundHook {
    pub treasury: String,
    pub treasury_id: [u8; 32],
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OutboundMessageContext {
    pub expected_treasury: [u8; 32],
    pub expected_vault: [u8; 20],
    pub expected_reference_deposit: Option<[u8; 20]>,
    pub require_attested: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InboundMessageContext {
    pub expected_treasury: String,
    pub expected_source_eoa: Option<[u8; 20]>,
    pub require_attested: bool,
}

impl Orb1Hook {
    pub fn encode(&self) -> Result<[u8; ORB1_HOOK_LEN], CctpError> {
        if self.digest == [0u8; 32] {
            return Err(CctpError::ZeroHookField("digest"));
        }
        if self.beneficiary == [0u8; 20] {
            return Err(CctpError::ZeroHookField("beneficiary"));
        }
        if self.reference_deposit == [0u8; 20] {
            return Err(CctpError::ZeroHookField("reference_deposit"));
        }
        if self.minimum == 0 {
            return Err(CctpError::NonPositiveAmount);
        }
        let mut out = [0u8; ORB1_HOOK_LEN];
        out[0..4].copy_from_slice(ORB1_HOOK_MAGIC);
        out[4..36].copy_from_slice(&self.digest);
        out[36..56].copy_from_slice(&self.beneficiary);
        out[56..76].copy_from_slice(&self.reference_deposit);
        out[76..92].copy_from_slice(&self.minimum.to_be_bytes());
        Ok(out)
    }

    pub fn decode(raw: &[u8]) -> Result<Self, CctpError> {
        if raw.len() != ORB1_HOOK_LEN {
            return Err(CctpError::InvalidHookLength {
                expected: ORB1_HOOK_LEN,
                actual: raw.len(),
            });
        }
        if &raw[0..4] != ORB1_HOOK_MAGIC {
            return Err(CctpError::InvalidHookMagic);
        }
        let mut digest = [0u8; 32];
        digest.copy_from_slice(&raw[4..36]);
        if digest == [0u8; 32] {
            return Err(CctpError::ZeroHookField("digest"));
        }
        let mut beneficiary = [0u8; 20];
        beneficiary.copy_from_slice(&raw[36..56]);
        if beneficiary == [0u8; 20] {
            return Err(CctpError::ZeroHookField("beneficiary"));
        }
        let mut reference_deposit = [0u8; 20];
        reference_deposit.copy_from_slice(&raw[56..76]);
        if reference_deposit == [0u8; 20] {
            return Err(CctpError::ZeroHookField("reference_deposit"));
        }
        let mut min_bytes = [0u8; 16];
        min_bytes.copy_from_slice(&raw[76..92]);
        let minimum = u128::from_be_bytes(min_bytes);
        if minimum == 0 {
            return Err(CctpError::NonPositiveAmount);
        }
        Ok(Self {
            digest,
            beneficiary,
            reference_deposit,
            minimum,
        })
    }
}

impl C1InboundHook {
    pub fn new(treasury: &str) -> Result<Self, CctpError> {
        let treasury_id = decode_stellar_strkey(treasury, Some(StellarAddressKind::Contract))?;
        Ok(Self {
            treasury: treasury.to_string(),
            treasury_id,
        })
    }

    pub fn encode(&self) -> Result<[u8; C1_HOOK_LEN], CctpError> {
        let decoded = decode_stellar_strkey(&self.treasury, Some(StellarAddressKind::Contract))?;
        if decoded != self.treasury_id {
            return Err(CctpError::InvalidStrKey("treasury_id mismatch"));
        }
        let raw_ascii = self.treasury.as_bytes();
        if raw_ascii.len() != C1_HOOK_RECIPIENT_LEN as usize {
            return Err(CctpError::InvalidStrKey("length must be 56"));
        }
        let mut out = [0u8; C1_HOOK_LEN];
        out[24..28].copy_from_slice(&C1_HOOK_VERSION.to_be_bytes());
        out[28..32].copy_from_slice(&C1_HOOK_RECIPIENT_LEN.to_be_bytes());
        out[32..88].copy_from_slice(raw_ascii);
        Ok(out)
    }

    pub fn decode(raw: &[u8]) -> Result<Self, CctpError> {
        if raw.len() != C1_HOOK_LEN {
            return Err(CctpError::InvalidHookLength {
                expected: C1_HOOK_LEN,
                actual: raw.len(),
            });
        }
        if raw[0..24] != [0u8; 24] {
            return Err(CctpError::InvalidHookPadding);
        }
        let version = read_u32_be(raw, 24);
        if version != C1_HOOK_VERSION {
            return Err(CctpError::InvalidHookVersion(version));
        }
        let recipient_len = read_u32_be(raw, 28);
        if recipient_len != C1_HOOK_RECIPIENT_LEN {
            return Err(CctpError::InvalidHookLength {
                expected: C1_HOOK_RECIPIENT_LEN as usize,
                actual: recipient_len as usize,
            });
        }
        let treasury = std::str::from_utf8(&raw[32..88])
            .map_err(|_| CctpError::InvalidStrKey("non-UTF8 C1 recipient"))?;
        Self::new(treasury)
    }
}

impl BurnBody {
    pub fn decode(raw: &[u8]) -> Result<Self, CctpError> {
        if raw.len() < CCTP_V2_BURN_BODY_MIN_LEN {
            return Err(CctpError::BodyTooShort);
        }
        let version = read_u32_be(raw, 0);
        if version != CCTP_V2_BURN_BODY_VERSION {
            return Err(CctpError::UnsupportedBodyVersion(version));
        }
        let burn_token = read_bytes32(raw, 4);
        let mint_recipient = read_bytes32(raw, 36);
        let amount = u256_be_to_u64(&read_bytes32(raw, 68))?;
        if amount == 0 {
            return Err(CctpError::NonPositiveAmount);
        }
        let message_sender = read_bytes32(raw, 100);
        let max_fee = u256_be_to_u64(&read_bytes32(raw, 132))?;
        let fee_executed = u256_be_to_u64(&read_bytes32(raw, 164))?;
        if max_fee >= amount {
            return Err(CctpError::FeeExceedsGross {
                fee: max_fee,
                gross: amount,
            });
        }
        if fee_executed >= amount {
            return Err(CctpError::FeeExceedsGross {
                fee: fee_executed,
                gross: amount,
            });
        }
        if fee_executed > max_fee {
            return Err(CctpError::FeeExceedsMaxFee {
                fee_executed,
                max_fee,
            });
        }
        let expiration_block = u256_be_to_u128(&read_bytes32(raw, 196))?;
        let hook_data = raw[228..].to_vec();
        Ok(Self {
            version,
            burn_token,
            mint_recipient,
            amount,
            message_sender,
            max_fee,
            fee_executed,
            expiration_block,
            hook_data,
        })
    }

    pub fn encode(&self) -> Result<Vec<u8>, CctpError> {
        if self.version != CCTP_V2_BURN_BODY_VERSION {
            return Err(CctpError::UnsupportedBodyVersion(self.version));
        }
        if self.amount == 0 {
            return Err(CctpError::NonPositiveAmount);
        }
        if self.max_fee >= self.amount {
            return Err(CctpError::FeeExceedsGross {
                fee: self.max_fee,
                gross: self.amount,
            });
        }
        if self.fee_executed >= self.amount {
            return Err(CctpError::FeeExceedsGross {
                fee: self.fee_executed,
                gross: self.amount,
            });
        }
        if self.fee_executed > self.max_fee {
            return Err(CctpError::FeeExceedsMaxFee {
                fee_executed: self.fee_executed,
                max_fee: self.max_fee,
            });
        }
        let mut out = Vec::with_capacity(CCTP_V2_BURN_BODY_MIN_LEN + self.hook_data.len());
        out.extend_from_slice(&self.version.to_be_bytes());
        out.extend_from_slice(&self.burn_token);
        out.extend_from_slice(&self.mint_recipient);
        out.extend_from_slice(&u64_to_u256_be(self.amount));
        out.extend_from_slice(&self.message_sender);
        out.extend_from_slice(&u64_to_u256_be(self.max_fee));
        out.extend_from_slice(&u64_to_u256_be(self.fee_executed));
        out.extend_from_slice(&u128_to_u256_be(self.expiration_block));
        out.extend_from_slice(&self.hook_data);
        Ok(out)
    }
}

pub fn decode_v2(raw: &[u8]) -> Result<CctpV2Message, CctpError> {
    if raw.len() < CCTP_V2_HEADER_LEN {
        return Err(CctpError::MessageTooShort);
    }
    let version = read_u32_be(raw, 0);
    if version != CCTP_V2_MESSAGE_VERSION {
        return Err(CctpError::UnsupportedMessageVersion(version));
    }
    let source_domain = read_u32_be(raw, 4);
    let destination_domain = read_u32_be(raw, 8);
    if source_domain == destination_domain {
        return Err(CctpError::DomainSwap {
            source: source_domain,
            destination: destination_domain,
        });
    }
    if !matches!(
        (source_domain, destination_domain),
        (STELLAR_TESTNET_DOMAIN, SEPOLIA_DOMAIN) | (SEPOLIA_DOMAIN, STELLAR_TESTNET_DOMAIN)
    ) {
        return Err(CctpError::InvalidDomain {
            source: source_domain,
            destination: destination_domain,
        });
    }
    let nonce = read_bytes32(raw, 12);
    let sender = read_bytes32(raw, 44);
    let recipient = read_bytes32(raw, 76);
    let destination_caller = read_bytes32(raw, 108);
    let min_finality_threshold = read_u32_be(raw, 140);
    if min_finality_threshold < STANDARD_MIN_FINALITY_THRESHOLD {
        return Err(CctpError::InsufficientFinality {
            threshold: min_finality_threshold,
            minimum: STANDARD_MIN_FINALITY_THRESHOLD,
        });
    }
    let finality_threshold_executed = read_u32_be(raw, 144);
    let message_body = raw[CCTP_V2_HEADER_LEN..].to_vec();
    let body = BurnBody::decode(&message_body)?;
    Ok(CctpV2Message {
        version,
        source_domain,
        destination_domain,
        nonce,
        sender,
        recipient,
        destination_caller,
        min_finality_threshold,
        finality_threshold_executed,
        message_body,
        body,
    })
}

pub fn encode_v2(msg: &CctpV2Message) -> Result<Vec<u8>, CctpError> {
    if msg.version != CCTP_V2_MESSAGE_VERSION {
        return Err(CctpError::UnsupportedMessageVersion(msg.version));
    }
    if msg.source_domain == msg.destination_domain {
        return Err(CctpError::DomainSwap {
            source: msg.source_domain,
            destination: msg.destination_domain,
        });
    }
    if msg.min_finality_threshold < STANDARD_MIN_FINALITY_THRESHOLD {
        return Err(CctpError::InsufficientFinality {
            threshold: msg.min_finality_threshold,
            minimum: STANDARD_MIN_FINALITY_THRESHOLD,
        });
    }
    let body_bytes = msg.body.encode()?;
    let mut out = Vec::with_capacity(CCTP_V2_HEADER_LEN + body_bytes.len());
    out.extend_from_slice(&msg.version.to_be_bytes());
    out.extend_from_slice(&msg.source_domain.to_be_bytes());
    out.extend_from_slice(&msg.destination_domain.to_be_bytes());
    out.extend_from_slice(&msg.nonce);
    out.extend_from_slice(&msg.sender);
    out.extend_from_slice(&msg.recipient);
    out.extend_from_slice(&msg.destination_caller);
    out.extend_from_slice(&msg.min_finality_threshold.to_be_bytes());
    out.extend_from_slice(&msg.finality_threshold_executed.to_be_bytes());
    out.extend_from_slice(&body_bytes);
    Ok(out)
}

pub fn validate_outbound_message(
    msg: &CctpV2Message,
    ctx: &OutboundMessageContext,
) -> Result<Orb1Hook, CctpError> {
    if msg.source_domain == SEPOLIA_DOMAIN && msg.destination_domain == STELLAR_TESTNET_DOMAIN {
        return Err(CctpError::DomainSwap {
            source: msg.source_domain,
            destination: msg.destination_domain,
        });
    }
    if msg.source_domain != STELLAR_TESTNET_DOMAIN || msg.destination_domain != SEPOLIA_DOMAIN {
        return Err(CctpError::InvalidDomain {
            source: msg.source_domain,
            destination: msg.destination_domain,
        });
    }
    if ctx.require_attested && msg.finality_threshold_executed < STANDARD_MIN_FINALITY_THRESHOLD {
        return Err(CctpError::InsufficientFinality {
            threshold: msg.finality_threshold_executed,
            minimum: STANDARD_MIN_FINALITY_THRESHOLD,
        });
    }
    let expected_sender = stellar_messenger_b32()?;
    if msg.sender != expected_sender {
        return Err(CctpError::WrongMessenger {
            expected: expected_sender,
            actual: msg.sender,
        });
    }
    let expected_recipient = sepolia_messenger_b32()?;
    if msg.recipient != expected_recipient {
        return Err(CctpError::WrongMessenger {
            expected: expected_recipient,
            actual: msg.recipient,
        });
    }
    if ctx.expected_vault == [0u8; 20] {
        return Err(CctpError::InvalidAddress("vault must not be zero"));
    }
    let vault_b32 = evm_to_bytes32(ctx.expected_vault);
    if msg.destination_caller != vault_b32 {
        return Err(CctpError::WrongDestinationCaller {
            expected: vault_b32,
            actual: msg.destination_caller,
        });
    }
    let expected_token = stellar_usdc_sac_b32()?;
    if msg.body.burn_token != expected_token {
        return Err(CctpError::WrongBurnToken {
            expected: expected_token,
            actual: msg.body.burn_token,
        });
    }
    if msg.body.mint_recipient != vault_b32 {
        return Err(CctpError::WrongMintRecipient {
            expected: vault_b32,
            actual: msg.body.mint_recipient,
        });
    }
    if msg.body.message_sender != ctx.expected_treasury {
        return Err(CctpError::WrongMessageSender {
            expected: ctx.expected_treasury,
            actual: msg.body.message_sender,
        });
    }
    let hook = Orb1Hook::decode(&msg.body.hook_data)?;
    if let Some(expected_ref) = ctx.expected_reference_deposit {
        if hook.reference_deposit != expected_ref {
            return Err(CctpError::InvalidAddress(
                "hook reference_deposit does not match pinned ReferenceDeposit",
            ));
        }
    }
    let net = u128::from(msg.body.amount - msg.body.fee_executed);
    if net < hook.minimum {
        return Err(CctpError::NetBelowMinimum {
            net,
            minimum: hook.minimum,
        });
    }
    Ok(hook)
}

pub fn validate_inbound_message(
    msg: &CctpV2Message,
    ctx: &InboundMessageContext,
) -> Result<C1InboundHook, CctpError> {
    if msg.source_domain == STELLAR_TESTNET_DOMAIN && msg.destination_domain == SEPOLIA_DOMAIN {
        return Err(CctpError::DomainSwap {
            source: msg.source_domain,
            destination: msg.destination_domain,
        });
    }
    if msg.source_domain != SEPOLIA_DOMAIN || msg.destination_domain != STELLAR_TESTNET_DOMAIN {
        return Err(CctpError::InvalidDomain {
            source: msg.source_domain,
            destination: msg.destination_domain,
        });
    }
    if ctx.require_attested && msg.finality_threshold_executed < STANDARD_MIN_FINALITY_THRESHOLD {
        return Err(CctpError::InsufficientFinality {
            threshold: msg.finality_threshold_executed,
            minimum: STANDARD_MIN_FINALITY_THRESHOLD,
        });
    }
    let expected_sender = sepolia_messenger_b32()?;
    if msg.sender != expected_sender {
        return Err(CctpError::WrongMessenger {
            expected: expected_sender,
            actual: msg.sender,
        });
    }
    let expected_recipient = stellar_messenger_b32()?;
    if msg.recipient != expected_recipient {
        return Err(CctpError::WrongMessenger {
            expected: expected_recipient,
            actual: msg.recipient,
        });
    }
    let expected_forwarder = stellar_forwarder_b32()?;
    if msg.destination_caller != expected_forwarder {
        return Err(CctpError::WrongDestinationCaller {
            expected: expected_forwarder,
            actual: msg.destination_caller,
        });
    }
    let expected_token = sepolia_usdc_b32()?;
    if msg.body.burn_token != expected_token {
        return Err(CctpError::WrongBurnToken {
            expected: expected_token,
            actual: msg.body.burn_token,
        });
    }
    if msg.body.mint_recipient != expected_forwarder {
        return Err(CctpError::WrongMintRecipient {
            expected: expected_forwarder,
            actual: msg.body.mint_recipient,
        });
    }
    let sender_evm = bytes32_to_evm(&msg.body.message_sender)?;
    if sender_evm == [0u8; 20] {
        return Err(CctpError::InvalidAddress(
            "inbound message_sender must be nonzero",
        ));
    }
    if let Some(expected_eoa) = ctx.expected_source_eoa {
        let expected_b32 = evm_to_bytes32(expected_eoa);
        if msg.body.message_sender != expected_b32 {
            return Err(CctpError::WrongMessageSender {
                expected: expected_b32,
                actual: msg.body.message_sender,
            });
        }
    }
    let hook = C1InboundHook::decode(&msg.body.hook_data)?;
    let expected_treasury_id =
        decode_stellar_strkey(&ctx.expected_treasury, Some(StellarAddressKind::Contract))?;
    if hook.treasury != ctx.expected_treasury || hook.treasury_id != expected_treasury_id {
        return Err(CctpError::InvalidAddress("C1 hook treasury mismatch"));
    }
    Ok(hook)
}

/// Route-bound direction gate: only the two CCTP routes exist, and a reversed message is a swap.
pub fn validate_message_route(
    route: &orbitra_rail_common::RouteId,
    msg: &CctpV2Message,
) -> Result<(), CctpError> {
    use orbitra_rail_common::RouteId;
    let (src, dst) = match route {
        RouteId::CctpStellarSepoliaUsdcV1 => (STELLAR_TESTNET_DOMAIN, SEPOLIA_DOMAIN),
        RouteId::CctpSepoliaStellarUsdcV1 => (SEPOLIA_DOMAIN, STELLAR_TESTNET_DOMAIN),
        _ => return Err(CctpError::UnsupportedRoute),
    };
    if msg.source_domain == dst && msg.destination_domain == src {
        return Err(CctpError::DomainSwap {
            source: msg.source_domain,
            destination: msg.destination_domain,
        });
    }
    if msg.source_domain != src || msg.destination_domain != dst {
        return Err(CctpError::InvalidDomain {
            source: msg.source_domain,
            destination: msg.destination_domain,
        });
    }
    Ok(())
}

pub fn stellar_to_message_units(stellar_amount: i128) -> Result<u64, CctpError> {
    if stellar_amount <= 0 {
        return Err(CctpError::NonPositiveAmount);
    }
    if stellar_amount % 10 != 0 {
        return Err(CctpError::SeventhDigitDust(stellar_amount));
    }
    let msg_units = stellar_amount / 10;
    u64::try_from(msg_units).map_err(|_| CctpError::AmountOverflow)
}

pub fn stellar_fee_to_message_units(stellar_fee: i128) -> Result<u64, CctpError> {
    if stellar_fee < 0 {
        return Err(CctpError::InvalidAmountFormat);
    }
    if stellar_fee % 10 != 0 {
        return Err(CctpError::SeventhDigitDust(stellar_fee));
    }
    let msg_units = stellar_fee / 10;
    u64::try_from(msg_units).map_err(|_| CctpError::AmountOverflow)
}

pub fn message_to_stellar_units(message_amount: u64) -> Result<i128, CctpError> {
    if message_amount == 0 {
        return Err(CctpError::NonPositiveAmount);
    }
    i128::from(message_amount)
        .checked_mul(10)
        .ok_or(CctpError::AmountOverflow)
}

pub fn message_fee_to_stellar_units(message_fee: u64) -> Result<i128, CctpError> {
    i128::from(message_fee)
        .checked_mul(10)
        .ok_or(CctpError::AmountOverflow)
}

pub fn compute_fee_cap_message_units(
    quoted_fee_msg: u64,
    policy_fee_cap_msg: Option<u64>,
) -> Result<u64, CctpError> {
    let buffered = (u128::from(quoted_fee_msg)
        .checked_mul(120)
        .and_then(|v| v.checked_add(99))
        .ok_or(CctpError::AmountOverflow)?)
        / 100;
    let buffered_u64 = u64::try_from(buffered).map_err(|_| CctpError::AmountOverflow)?;
    if let Some(policy_cap) = policy_fee_cap_msg {
        if policy_cap < quoted_fee_msg {
            return Err(CctpError::FeeBelowRequired {
                provided: policy_cap,
                required: quoted_fee_msg,
            });
        }
        Ok(buffered_u64.min(policy_cap))
    } else {
        Ok(buffered_u64)
    }
}

pub fn stellar_messenger_b32() -> Result<[u8; 32], CctpError> {
    decode_stellar_strkey(STELLAR_MESSENGER, Some(StellarAddressKind::Contract))
}

pub fn stellar_transmitter_b32() -> Result<[u8; 32], CctpError> {
    decode_stellar_strkey(STELLAR_TRANSMITTER, Some(StellarAddressKind::Contract))
}

pub fn stellar_forwarder_b32() -> Result<[u8; 32], CctpError> {
    decode_stellar_strkey(STELLAR_FORWARDER, Some(StellarAddressKind::Contract))
}

pub fn stellar_usdc_sac_b32() -> Result<[u8; 32], CctpError> {
    decode_stellar_strkey(STELLAR_USDC_SAC, Some(StellarAddressKind::Contract))
}

pub fn sepolia_messenger_b32() -> Result<[u8; 32], CctpError> {
    Ok(evm_to_bytes32(parse_evm_address_hex(SEPOLIA_MESSENGER)?))
}

pub fn sepolia_transmitter_b32() -> Result<[u8; 32], CctpError> {
    Ok(evm_to_bytes32(parse_evm_address_hex(SEPOLIA_TRANSMITTER)?))
}

pub fn sepolia_usdc_b32() -> Result<[u8; 32], CctpError> {
    Ok(evm_to_bytes32(parse_evm_address_hex(SEPOLIA_USDC_ERC20)?))
}

pub fn stellar_testnet_network_hash() -> [u8; 32] {
    sha256(STELLAR_TESTNET_PASSPHRASE.as_bytes())
}

pub fn evm_to_bytes32(addr: [u8; 20]) -> [u8; 32] {
    let mut out = [0u8; 32];
    out[12..32].copy_from_slice(&addr);
    out
}

pub fn bytes32_to_evm(b32: &[u8; 32]) -> Result<[u8; 20], CctpError> {
    if b32[0..12] != [0u8; 12] {
        return Err(CctpError::InvalidAddress(
            "bytes32 EVM address has nonzero high padding",
        ));
    }
    let mut out = [0u8; 20];
    out.copy_from_slice(&b32[12..32]);
    Ok(out)
}

pub fn parse_evm_address(addr: &str) -> Result<[u8; 20], CctpError> {
    let hex_part = addr
        .strip_prefix("0x")
        .ok_or(CctpError::InvalidAddress("EVM address must start with 0x"))?;
    if hex_part.len() != 40
        || !hex_part
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    {
        return Err(CctpError::InvalidAddress(
            "canonical EVM address must be 0x followed by 40 lowercase hex digits",
        ));
    }
    decode_hex_20(hex_part)
}

pub fn parse_evm_address_hex(addr: &str) -> Result<[u8; 20], CctpError> {
    let hex_part = addr
        .strip_prefix("0x")
        .ok_or(CctpError::InvalidAddress("EVM address must start with 0x"))?;
    if hex_part.len() != 40 {
        return Err(CctpError::InvalidAddress(
            "EVM address must have 40 hex digits",
        ));
    }
    decode_hex_20(hex_part)
}

pub fn decode_stellar_strkey(
    strkey: &str,
    expected_kind: Option<StellarAddressKind>,
) -> Result<[u8; 32], CctpError> {
    let bytes = strkey.as_bytes();
    if bytes.len() != 56 {
        return Err(CctpError::InvalidStrKey("StrKey must be 56 characters"));
    }
    let expected_version = match bytes[0] {
        b'G' => {
            if expected_kind == Some(StellarAddressKind::Contract) {
                return Err(CctpError::InvalidStrKey(
                    "expected C contract StrKey, got G account",
                ));
            }
            48u8
        }
        b'C' => {
            if expected_kind == Some(StellarAddressKind::Account) {
                return Err(CctpError::InvalidStrKey(
                    "expected G account StrKey, got C contract",
                ));
            }
            16u8
        }
        _ => return Err(CctpError::InvalidStrKey("StrKey must start with G or C")),
    };
    let decoded = base32_decode_56(bytes)?;
    if decoded[0] != expected_version {
        return Err(CctpError::InvalidStrKey("unexpected StrKey version byte"));
    }
    let crc = crc16_xmodem(&decoded[..33]);
    let trailing = u16::from_le_bytes([decoded[33], decoded[34]]);
    if crc != trailing {
        return Err(CctpError::InvalidStrKey("StrKey CRC16 checksum mismatch"));
    }
    let mut payload = [0u8; 32];
    payload.copy_from_slice(&decoded[1..33]);
    Ok(payload)
}

pub fn encode_stellar_strkey(kind: StellarAddressKind, payload: &[u8; 32]) -> String {
    let version = match kind {
        StellarAddressKind::Account => 48u8,
        StellarAddressKind::Contract => 16u8,
    };
    let mut raw = [0u8; 35];
    raw[0] = version;
    raw[1..33].copy_from_slice(payload);
    let crc = crc16_xmodem(&raw[..33]).to_le_bytes();
    raw[33] = crc[0];
    raw[34] = crc[1];
    base32_encode_35(&raw)
}

pub fn parse_canonical_amount(s: &str) -> Result<i128, CctpError> {
    if s.is_empty() || s.len() > 38 {
        return Err(CctpError::InvalidAmountFormat);
    }
    if s == "0" {
        return Ok(0);
    }
    let bytes = s.as_bytes();
    if !matches!(bytes[0], b'1'..=b'9') || !bytes[1..].iter().all(|b| b.is_ascii_digit()) {
        return Err(CctpError::InvalidAmountFormat);
    }
    let value: u128 = s.parse().map_err(|_| CctpError::InvalidAmountFormat)?;
    if value > 99_999_999_999_999_999_999_999_999_999_999_999_999u128 {
        return Err(CctpError::AmountOverflow);
    }
    i128::try_from(value).map_err(|_| CctpError::AmountOverflow)
}

pub fn u256_be_to_u64(raw: &[u8; 32]) -> Result<u64, CctpError> {
    if raw[..24] != [0u8; 24] {
        return Err(CctpError::AmountOverflow);
    }
    let mut bytes = [0u8; 8];
    bytes.copy_from_slice(&raw[24..32]);
    Ok(u64::from_be_bytes(bytes))
}

pub fn u256_be_to_u128(raw: &[u8; 32]) -> Result<u128, CctpError> {
    if raw[..16] != [0u8; 16] {
        return Err(CctpError::AmountOverflow);
    }
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&raw[16..32]);
    Ok(u128::from_be_bytes(bytes))
}

pub fn u64_to_u256_be(v: u64) -> [u8; 32] {
    let mut out = [0u8; 32];
    out[24..32].copy_from_slice(&v.to_be_bytes());
    out
}

pub fn u128_to_u256_be(v: u128) -> [u8; 32] {
    let mut out = [0u8; 32];
    out[16..32].copy_from_slice(&v.to_be_bytes());
    out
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

pub fn hex_decode_prefixed(s: &str) -> Result<Vec<u8>, CctpError> {
    let hex_part = s.strip_prefix("0x").ok_or(CctpError::InvalidHex)?;
    if hex_part.len() % 2 != 0 {
        return Err(CctpError::InvalidHex);
    }
    let bytes = hex_part.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for chunk in bytes.as_chunks::<2>().0 {
        let hi = hex_val(chunk[0]).ok_or(CctpError::InvalidHex)?;
        let lo = hex_val(chunk[1]).ok_or(CctpError::InvalidHex)?;
        out.push((hi << 4) | lo);
    }
    Ok(out)
}

pub fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((triple >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(triple & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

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
        for (i, word) in w.iter_mut().take(16).enumerate() {
            let off = i * 4;
            *word =
                u32::from_be_bytes([block[off], block[off + 1], block[off + 2], block[off + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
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

    let mut digest = [0u8; 32];
    for (i, word) in state.iter().enumerate() {
        digest[i * 4..(i + 1) * 4].copy_from_slice(&word.to_be_bytes());
    }
    digest
}

fn read_u32_be(buf: &[u8], offset: usize) -> u32 {
    u32::from_be_bytes([
        buf[offset],
        buf[offset + 1],
        buf[offset + 2],
        buf[offset + 3],
    ])
}

fn read_bytes32(buf: &[u8], offset: usize) -> [u8; 32] {
    let mut out = [0u8; 32];
    out.copy_from_slice(&buf[offset..offset + 32]);
    out
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn decode_hex_20(hex_part: &str) -> Result<[u8; 20], CctpError> {
    let bytes = hex_part.as_bytes();
    let mut out = [0u8; 20];
    for (i, chunk) in bytes.as_chunks::<2>().0.iter().enumerate() {
        let hi = hex_val(chunk[0]).ok_or(CctpError::InvalidAddress("non-hex EVM character"))?;
        let lo = hex_val(chunk[1]).ok_or(CctpError::InvalidAddress("non-hex EVM character"))?;
        out[i] = (hi << 4) | lo;
    }
    Ok(out)
}

fn crc16_xmodem(data: &[u8]) -> u16 {
    let mut crc: u16 = 0;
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

fn base32_decode_56(input: &[u8]) -> Result<[u8; 35], CctpError> {
    if input.len() != 56 {
        return Err(CctpError::InvalidStrKey("StrKey must be 56 characters"));
    }
    let mut out = [0u8; 35];
    let mut acc: u32 = 0;
    let mut bits: u32 = 0;
    let mut idx = 0usize;
    for &b in input {
        let val = match b {
            b'A'..=b'Z' => u32::from(b - b'A'),
            b'2'..=b'7' => u32::from(b - b'2' + 26),
            _ => return Err(CctpError::InvalidStrKey("invalid base32 character")),
        };
        acc = (acc << 5) | val;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out[idx] = ((acc >> bits) & 0xff) as u8;
            idx += 1;
        }
    }
    if bits != 0 || idx != 35 {
        return Err(CctpError::InvalidStrKey("invalid base32 bit alignment"));
    }
    Ok(out)
}

fn base32_encode_35(input: &[u8; 35]) -> String {
    const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let mut out = String::with_capacity(56);
    let mut acc: u32 = 0;
    let mut bits: u32 = 0;
    for &b in input {
        acc = (acc << 8) | u32::from(b);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(ALPHABET[((acc >> bits) & 0x1f) as usize] as char);
        }
    }
    out
}
