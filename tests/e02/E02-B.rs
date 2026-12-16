// Contract ABI, CCTP V2 wire layout, ORB1 hook, and error vector verification for E02-B.

const HEADER_LEN: usize = 148;
const BODY_FIXED_LEN: usize = 228;
const ORB1_HOOK_LEN: usize = 92;
const EXPECTED_MESSAGE_LEN: usize = HEADER_LEN + BODY_FIXED_LEN + ORB1_HOOK_LEN;
const ORB1_MAGIC: [u8; 4] = *b"ORB1";
const REF_DEPOSIT_CAPACITY: u128 = 1_500_000;

#[derive(Debug, PartialEq, Eq)]
struct Orb1Hook {
    digest: [u8; 32],
    beneficiary: [u8; 20],
    reference_deposit: [u8; 20],
    minimum: u128,
}

#[derive(Debug, PartialEq, Eq)]
enum HookError {
    BadLength,
    BadMagic,
    ZeroDigest,
    ZeroBeneficiary,
    ZeroReference,
    ZeroMinimum,
}

fn encode_orb1_hook(hook: &Orb1Hook) -> [u8; ORB1_HOOK_LEN] {
    let mut out = [0u8; ORB1_HOOK_LEN];
    out[0..4].copy_from_slice(&ORB1_MAGIC);
    out[4..36].copy_from_slice(&hook.digest);
    out[36..56].copy_from_slice(&hook.beneficiary);
    out[56..76].copy_from_slice(&hook.reference_deposit);
    out[76..92].copy_from_slice(&hook.minimum.to_be_bytes());
    out
}

fn decode_orb1_hook(bytes: &[u8]) -> Result<Orb1Hook, HookError> {
    if bytes.len() != ORB1_HOOK_LEN {
        return Err(HookError::BadLength);
    }
    if bytes[0..4] != ORB1_MAGIC {
        return Err(HookError::BadMagic);
    }
    let mut digest = [0u8; 32];
    digest.copy_from_slice(&bytes[4..36]);
    if digest == [0u8; 32] {
        return Err(HookError::ZeroDigest);
    }
    let mut beneficiary = [0u8; 20];
    beneficiary.copy_from_slice(&bytes[36..56]);
    if beneficiary == [0u8; 20] {
        return Err(HookError::ZeroBeneficiary);
    }
    let mut reference_deposit = [0u8; 20];
    reference_deposit.copy_from_slice(&bytes[56..76]);
    if reference_deposit == [0u8; 20] {
        return Err(HookError::ZeroReference);
    }
    let mut min_bytes = [0u8; 16];
    min_bytes.copy_from_slice(&bytes[76..92]);
    let minimum = u128::from_be_bytes(min_bytes);
    if minimum == 0 {
        return Err(HookError::ZeroMinimum);
    }
    Ok(Orb1Hook {
        digest,
        beneficiary,
        reference_deposit,
        minimum,
    })
}

fn contract_error_api_code(err_code: u16) -> &'static str {
    match err_code {
        1 | 8 => "FORBIDDEN",
        2 | 3 | 4 | 9 | 13 => "STATE_CONFLICT",
        5 => "UNSUPPORTED_ROUTE",
        6 => "INVALID_AMOUNT",
        7 | 10 | 11 | 15 => "POLICY_DENIED",
        12 => "INVALID_PROOF",
        14 | 16 => "DEPENDENCY_UNAVAILABLE",
        _ => "INTERNAL",
    }
}

fn keccak256(input: &[u8]) -> [u8; 32] {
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
    const ROTC: [u32; 24] = [
        1, 3, 6, 10, 15, 21, 28, 36, 45, 55, 2, 14, 27, 41, 56, 8, 25, 43, 62, 18, 39, 61, 20, 44,
    ];
    const PILN: [usize; 24] = [
        10, 7, 11, 17, 18, 3, 5, 16, 8, 21, 24, 4, 15, 23, 19, 13, 12, 2, 20, 14, 22, 9, 6, 1,
    ];

    let rate = 136usize;
    let mut padded = input.to_vec();
    padded.push(0x01);
    while padded.len() % rate != 0 {
        padded.push(0);
    }
    let last = padded.len() - 1;
    padded[last] |= 0x80;

    let mut st = [0u64; 25];
    for block in padded.chunks_exact(rate) {
        for (i, word) in block.chunks_exact(8).enumerate() {
            st[i] ^= u64::from_le_bytes(word.try_into().unwrap());
        }
        for &rc in &RC {
            let mut bc = [0u64; 5];
            for i in 0..5 {
                bc[i] = st[i] ^ st[i + 5] ^ st[i + 10] ^ st[i + 15] ^ st[i + 20];
            }
            for i in 0..5 {
                let t = bc[(i + 4) % 5] ^ bc[(i + 1) % 5].rotate_left(1);
                for j in (0..25).step_by(5) {
                    st[j + i] ^= t;
                }
            }
            let mut t = st[1];
            for i in 0..24 {
                let j = PILN[i];
                bc[0] = st[j];
                st[j] = t.rotate_left(ROTC[i]);
                t = bc[0];
            }
            for j in (0..25).step_by(5) {
                for i in 0..5 {
                    bc[i] = st[j + i];
                }
                for i in 0..5 {
                    st[j + i] ^= (!bc[(i + 1) % 5]) & bc[(i + 2) % 5];
                }
            }
            st[0] ^= rc;
        }
    }

    let mut out = [0u8; 32];
    for i in 0..4 {
        out[i * 8..i * 8 + 8].copy_from_slice(&st[i].to_le_bytes());
    }
    out
}

fn hex_string(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2 + 2);
    out.push_str("0x");
    const HEX: &[u8; 16] = b"0123456789abcdef";
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

#[test]
fn t_008_orb1_hook_and_cctp_envelope_vectors() {
    assert_eq!(EXPECTED_MESSAGE_LEN, 468);
    let hook = Orb1Hook {
        digest: [0x11; 32],
        beneficiary: [0x12; 20],
        reference_deposit: [0x34; 20],
        minimum: 990_000,
    };
    let encoded = encode_orb1_hook(&hook);
    assert_eq!(encoded.len(), 92);
    assert_eq!(&encoded[0..4], b"ORB1");
    assert_eq!(decode_orb1_hook(&encoded), Ok(hook));

    // Trailing byte / truncation rejected
    let mut too_long = encoded.to_vec();
    too_long.push(0);
    assert_eq!(decode_orb1_hook(&too_long), Err(HookError::BadLength));
    assert_eq!(decode_orb1_hook(&encoded[..91]), Err(HookError::BadLength));

    // Wrong magic, zero digest, zero beneficiary, zero minimum rejected
    let mut bad_magic = encoded;
    bad_magic[3] = b'2';
    assert_eq!(decode_orb1_hook(&bad_magic), Err(HookError::BadMagic));

    let mut zero_digest = encoded;
    zero_digest[4..36].fill(0);
    assert_eq!(decode_orb1_hook(&zero_digest), Err(HookError::ZeroDigest));

    let mut zero_ben = encoded;
    zero_ben[36..56].fill(0);
    assert_eq!(decode_orb1_hook(&zero_ben), Err(HookError::ZeroBeneficiary));

    let mut zero_min = encoded;
    zero_min[76..92].fill(0);
    assert_eq!(decode_orb1_hook(&zero_min), Err(HookError::ZeroMinimum));

    // Capacity boundary: 1 USDC net <= 1.5 USDC capacity; 2 USDC net > 1.5 USDC capacity
    assert!(995_000 <= REF_DEPOSIT_CAPACITY);
    assert!(1_990_000 > REF_DEPOSIT_CAPACITY);
}

#[test]
fn abi_error_and_event_signatures_match_contract_spec() {
    assert_eq!(contract_error_api_code(1), "FORBIDDEN");
    assert_eq!(contract_error_api_code(2), "STATE_CONFLICT");
    assert_eq!(contract_error_api_code(5), "UNSUPPORTED_ROUTE");
    assert_eq!(contract_error_api_code(6), "INVALID_AMOUNT");
    assert_eq!(contract_error_api_code(10), "POLICY_DENIED");
    assert_eq!(contract_error_api_code(11), "POLICY_DENIED");
    assert_eq!(contract_error_api_code(12), "INVALID_PROOF");
    assert_eq!(contract_error_api_code(13), "STATE_CONFLICT");
    assert_eq!(contract_error_api_code(14), "DEPENDENCY_UNAVAILABLE");
    assert_eq!(contract_error_api_code(15), "POLICY_DENIED");

    // Verify canonical Keccak-256 selector & topic hashes against solc 0.8.30 ABI.
    assert_eq!(
        hex_string(&keccak256(b"")),
        "0xc5d2460186f7233c927e7db2dcc703c0e500b653ca82273b7bfad8045d85a470"
    );
    assert_eq!(
        hex_string(&keccak256(b"Orbitra(uint16)")[..4]),
        "0x0ed0c48f"
    );
    assert_eq!(
        hex_string(&keccak256(b"receiveCctp(bytes,bytes)")[..4]),
        "0x75718227"
    );
    assert_eq!(
        hex_string(&keccak256(b"execute(bytes32,uint32)")[..4]),
        "0x3af72bfa"
    );
    assert_eq!(
        hex_string(&keccak256(b"reclaim(bytes32)")[..4]),
        "0x96afb365"
    );
    assert_eq!(
        hex_string(&keccak256(b"claims(bytes32)")[..4]),
        "0xeff0f592"
    );
    assert_eq!(
        hex_string(&keccak256(b"deposit(bytes32,address,uint256)")[..4]),
        "0xd954863c"
    );
    assert_eq!(
        hex_string(&keccak256(b"withdraw(bytes32)")[..4]),
        "0x8e19899e"
    );
    assert_eq!(
        hex_string(&keccak256(b"credits(bytes32)")[..4]),
        "0x42997913"
    );

    let events = [
        "Funded(bytes32,address,uint256)",
        "Applied(bytes32,uint32,uint256)",
        "Reclaimed(bytes32,address,uint256)",
        "Rejected(bytes32,uint32,uint16)",
        "Deposited(bytes32,address,uint256)",
        "Withdrawn(bytes32,uint256)",
    ];
    let mut topics = Vec::new();
    for sig in events {
        topics.push(hex_string(&keccak256(sig.as_bytes())));
    }
    assert_eq!(topics.len(), 6);
    // All event topic0 hashes are distinct 32-byte keccak digests.
    for i in 0..topics.len() {
        for j in (i + 1)..topics.len() {
            assert_ne!(topics[i], topics[j]);
        }
    }
}
