use ed25519_dalek::{Signature as EdSignature, SigningKey, VerifyingKey as EdVerifyingKey};
use k256::ecdsa::{RecoveryId, Signature as K256Signature, VerifyingKey as K256VerifyingKey};
use sha3::{Digest as Sha3Digest, Keccak256};
use stellar_strkey::ed25519::PublicKey as StrkeyPublicKey;
use stellar_xdr::curr::{
    DataValue, DecoratedSignature, Hash, Limits, ManageDataOp, Memo, MuxedAccount, Operation,
    OperationBody, Preconditions, ReadXdr, SequenceNumber, Signature, SignatureHint, String64,
    TimeBounds, TimePoint, Transaction, TransactionEnvelope, TransactionExt,
    TransactionSignaturePayload, TransactionSignaturePayloadTaggedTransaction,
    TransactionV1Envelope, Uint256, WriteXdr,
};

use crate::auth::{base64_encode, ct_eq, format_utc_rfc3339, sha256};
use crate::treasury::parse_rfc3339_utc_seconds;

pub const STELLAR_TESTNET_PASSPHRASE: &str = "Test SDF Network ; September 2015";
pub const SEPOLIA_CHAIN_ID: u64 = 11_155_111;
const MAX_CHALLENGE_XDR_BYTES: usize = 16_384;
const SEP10_BASE_FEE: u32 = 100;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChallengePurpose {
    Login,
    Register,
    AcceptInvite,
    LinkAccount,
}

impl ChallengePurpose {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Login => "LOGIN",
            Self::Register => "REGISTER",
            Self::AcceptInvite => "ACCEPT_INVITE",
            Self::LinkAccount => "LINK_ACCOUNT",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Sep10Challenge {
    pub unsigned_xdr_b64: String,
    pub tx_hash: [u8; 32],
    pub server_pubkey: [u8; 32],
    pub client_account: String,
    pub expires_at: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VerifiedSep10Proof {
    pub client_account: String,
    pub tx_hash: [u8; 32],
    pub purpose: ChallengePurpose,
    pub expires_at: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VerifiedSiweProof {
    pub address_lower: String,
    pub chain_id: u64,
    pub nonce: String,
    pub request_id: String,
    pub message_digest: [u8; 32],
    pub expires_at: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IdentityError {
    InvalidInput,
    InvalidXdr,
    EnvelopeMismatch,
    InvalidSequence,
    InvalidOperations,
    InvalidTimeBounds,
    Expired,
    NotYetValid,
    InvalidSignature,
    MissingSignature,
    DuplicateSignature,
    AddressMismatch,
    FieldMismatch,
}

fn decode_g_account(account: &str) -> Result<[u8; 32], IdentityError> {
    let parsed = StrkeyPublicKey::from_string(account).map_err(|_| IdentityError::InvalidInput)?;
    Ok(parsed.0)
}

fn to_string64(raw: &str) -> Result<String64, IdentityError> {
    if raw.is_empty() || raw.len() > 64 {
        return Err(IdentityError::InvalidInput);
    }
    raw.as_bytes()
        .to_vec()
        .try_into()
        .map_err(|_| IdentityError::InvalidInput)
}

fn to_data_value(raw: &[u8]) -> Result<DataValue, IdentityError> {
    if raw.is_empty() || raw.len() > 64 {
        return Err(IdentityError::InvalidInput);
    }
    raw.to_vec()
        .try_into()
        .map(DataValue)
        .map_err(|_| IdentityError::InvalidInput)
}

fn tx_signature_hash(tx: &Transaction, passphrase: &str) -> Result<[u8; 32], IdentityError> {
    let network_id = Hash(sha256(passphrase.as_bytes()));
    let payload = TransactionSignaturePayload {
        network_id,
        tagged_transaction: TransactionSignaturePayloadTaggedTransaction::Tx(tx.clone()),
    };
    let bytes = payload
        .to_xdr(Limits::len(MAX_CHALLENGE_XDR_BYTES))
        .map_err(|_| IdentityError::InvalidXdr)?;
    Ok(sha256(&bytes))
}

fn make_hint(pubkey: &[u8; 32]) -> SignatureHint {
    let mut hint = [0u8; 4];
    hint.copy_from_slice(&pubkey[28..32]);
    SignatureHint(hint)
}

fn sign_ed25519(
    signing_key: &SigningKey,
    msg: &[u8; 32],
) -> Result<DecoratedSignature, IdentityError> {
    use ed25519_dalek::Signer;
    let sig: EdSignature = signing_key.sign(msg);
    let pubkey = signing_key.verifying_key().to_bytes();
    let signature = Signature(
        sig.to_bytes()
            .to_vec()
            .try_into()
            .map_err(|_| IdentityError::InvalidSignature)?,
    );
    Ok(DecoratedSignature {
        hint: make_hint(&pubkey),
        signature,
    })
}

fn verify_decorated_ed25519(
    signatures: &[DecoratedSignature],
    expected_pubkey: &[u8; 32],
    tx_hash: &[u8; 32],
) -> Result<(), IdentityError> {
    let expected_hint = make_hint(expected_pubkey);
    let vk =
        EdVerifyingKey::from_bytes(expected_pubkey).map_err(|_| IdentityError::InvalidInput)?;
    let mut matched = 0usize;
    for ds in signatures {
        if ds.hint != expected_hint {
            continue;
        }
        let sig_bytes: [u8; 64] = ds
            .signature
            .0
            .as_slice()
            .try_into()
            .map_err(|_| IdentityError::InvalidSignature)?;
        let sig = EdSignature::from_bytes(&sig_bytes);
        if vk.verify_strict(tx_hash, &sig).is_ok() {
            matched += 1;
        }
    }
    match matched {
        0 => Err(IdentityError::MissingSignature),
        1 => Ok(()),
        _ => Err(IdentityError::DuplicateSignature),
    }
}

pub struct Sep10ChallengeParams<'a> {
    pub server_secret: &'a [u8; 32],
    pub client_account: &'a str,
    pub domain: &'a str,
    pub home_domain: &'a str,
    pub purpose: ChallengePurpose,
    pub nonce: &'a [u8; 32],
    pub issued_at: u64,
    pub expires_at: u64,
    pub network_passphrase: &'a str,
}

pub fn build_sep10_challenge(
    params: &Sep10ChallengeParams<'_>,
) -> Result<Sep10Challenge, IdentityError> {
    if params.expires_at < params.issued_at || params.network_passphrase.trim().is_empty() {
        return Err(IdentityError::InvalidInput);
    }
    let server_key = SigningKey::from_bytes(params.server_secret);
    let server_pubkey = server_key.verifying_key().to_bytes();
    let client_pubkey = decode_g_account(params.client_account)?;

    let auth_key = to_string64(&format!("{} auth", params.home_domain))?;
    let web_auth_key = to_string64("web_auth_domain")?;
    let purpose_key = to_string64("orbitra_purpose")?;
    let nonce_val = to_data_value(base64_encode(params.nonce).as_bytes())?;
    let domain_val = to_data_value(params.domain.as_bytes())?;
    let purpose_val = to_data_value(params.purpose.as_str().as_bytes())?;

    let ops = vec![
        Operation {
            source_account: Some(MuxedAccount::Ed25519(Uint256(client_pubkey))),
            body: OperationBody::ManageData(ManageDataOp {
                data_name: auth_key,
                data_value: Some(nonce_val),
            }),
        },
        Operation {
            source_account: Some(MuxedAccount::Ed25519(Uint256(server_pubkey))),
            body: OperationBody::ManageData(ManageDataOp {
                data_name: web_auth_key,
                data_value: Some(domain_val),
            }),
        },
        Operation {
            source_account: Some(MuxedAccount::Ed25519(Uint256(server_pubkey))),
            body: OperationBody::ManageData(ManageDataOp {
                data_name: purpose_key,
                data_value: Some(purpose_val),
            }),
        },
    ];

    let tx = Transaction {
        source_account: MuxedAccount::Ed25519(Uint256(server_pubkey)),
        fee: SEP10_BASE_FEE,
        seq_num: SequenceNumber(0),
        cond: Preconditions::Time(TimeBounds {
            min_time: TimePoint(params.issued_at),
            max_time: TimePoint(params.expires_at),
        }),
        memo: Memo::None,
        operations: ops
            .try_into()
            .map_err(|_| IdentityError::InvalidOperations)?,
        ext: TransactionExt::V0,
    };

    let tx_hash = tx_signature_hash(&tx, params.network_passphrase)?;
    let server_sig = sign_ed25519(&server_key, &tx_hash)?;
    let env = TransactionEnvelope::Tx(TransactionV1Envelope {
        tx,
        signatures: vec![server_sig]
            .try_into()
            .map_err(|_| IdentityError::InvalidSignature)?,
    });
    let unsigned_xdr_b64 = env
        .to_xdr_base64(Limits::len(MAX_CHALLENGE_XDR_BYTES))
        .map_err(|_| IdentityError::InvalidXdr)?;

    Ok(Sep10Challenge {
        unsigned_xdr_b64,
        tx_hash,
        server_pubkey,
        client_account: params.client_account.to_owned(),
        expires_at: params.expires_at,
    })
}

pub struct Sep10VerifyParams<'a> {
    pub signed_xdr_b64: &'a str,
    pub expected_challenge_xdr_b64: &'a str,
    pub expected_server_pubkey: &'a [u8; 32],
    pub expected_client_account: &'a str,
    pub expected_domain: &'a str,
    pub expected_home_domain: &'a str,
    pub expected_purpose: ChallengePurpose,
    pub network_passphrase: &'a str,
    pub now_secs: u64,
}

pub fn verify_sep10_response(
    params: &Sep10VerifyParams<'_>,
) -> Result<VerifiedSep10Proof, IdentityError> {
    let expected_client_pubkey = decode_g_account(params.expected_client_account)?;
    let limits = Limits::len(MAX_CHALLENGE_XDR_BYTES);
    let expected_env =
        TransactionEnvelope::from_xdr_base64(params.expected_challenge_xdr_b64, limits.clone())
            .map_err(|_| IdentityError::InvalidXdr)?;
    let signed_env = TransactionEnvelope::from_xdr_base64(params.signed_xdr_b64, limits)
        .map_err(|_| IdentityError::InvalidXdr)?;

    let (TransactionEnvelope::Tx(expected_v1), TransactionEnvelope::Tx(signed_v1)) =
        (expected_env, signed_env)
    else {
        return Err(IdentityError::EnvelopeMismatch);
    };

    if expected_v1.tx != signed_v1.tx {
        return Err(IdentityError::EnvelopeMismatch);
    }

    let tx = &signed_v1.tx;
    if tx.seq_num != SequenceNumber(0) {
        return Err(IdentityError::InvalidSequence);
    }
    if tx.source_account != MuxedAccount::Ed25519(Uint256(*params.expected_server_pubkey)) {
        return Err(IdentityError::EnvelopeMismatch);
    }

    let Preconditions::Time(tb) = &tx.cond else {
        return Err(IdentityError::InvalidTimeBounds);
    };
    if params.now_secs < tb.min_time.0 {
        return Err(IdentityError::NotYetValid);
    }
    if params.now_secs > tb.max_time.0 {
        return Err(IdentityError::Expired);
    }

    if tx.operations.len() != 3 {
        return Err(IdentityError::InvalidOperations);
    }
    let expected_auth_key = format!("{} auth", params.expected_home_domain);
    match (&tx.operations[0].source_account, &tx.operations[0].body) {
        (Some(MuxedAccount::Ed25519(Uint256(src))), OperationBody::ManageData(op))
            if src == &expected_client_pubkey
                && op.data_name.as_vec().as_slice() == expected_auth_key.as_bytes()
                && op.data_value.is_some() => {}
        _ => return Err(IdentityError::InvalidOperations),
    }
    match (&tx.operations[1].source_account, &tx.operations[1].body) {
        (Some(MuxedAccount::Ed25519(Uint256(src))), OperationBody::ManageData(op))
            if src == params.expected_server_pubkey
                && op.data_name.as_vec().as_slice() == b"web_auth_domain"
                && op.data_value.as_ref().map(|v| v.0.as_slice())
                    == Some(params.expected_domain.as_bytes()) => {}
        _ => return Err(IdentityError::InvalidOperations),
    }
    match (&tx.operations[2].source_account, &tx.operations[2].body) {
        (Some(MuxedAccount::Ed25519(Uint256(src))), OperationBody::ManageData(op))
            if src == params.expected_server_pubkey
                && op.data_name.as_vec().as_slice() == b"orbitra_purpose"
                && op.data_value.as_ref().map(|v| v.0.as_slice())
                    == Some(params.expected_purpose.as_str().as_bytes()) => {}
        _ => return Err(IdentityError::InvalidOperations),
    }

    if signed_v1.signatures.len() != 2 {
        return Err(IdentityError::InvalidSignature);
    }

    let tx_hash = tx_signature_hash(tx, params.network_passphrase)?;
    verify_decorated_ed25519(
        &signed_v1.signatures,
        params.expected_server_pubkey,
        &tx_hash,
    )?;
    verify_decorated_ed25519(&signed_v1.signatures, &expected_client_pubkey, &tx_hash)?;

    Ok(VerifiedSep10Proof {
        client_account: params.expected_client_account.to_owned(),
        tx_hash,
        purpose: params.expected_purpose,
        expires_at: tb.max_time.0,
    })
}

pub struct SiweMessageParams<'a> {
    pub domain: &'a str,
    pub address: &'a str,
    pub statement: &'a str,
    pub uri: &'a str,
    pub chain_id: u64,
    pub nonce: &'a str,
    pub issued_at: u64,
    pub expires_at: u64,
    pub request_id: &'a str,
}

pub fn format_siwe_message(params: &SiweMessageParams<'_>) -> Result<String, IdentityError> {
    if params.domain.is_empty()
        || params.uri.is_empty()
        || params.nonce.len() < 8
        || params.expires_at < params.issued_at
        || params.request_id.is_empty()
        || params.statement.contains('\n')
        || params.statement.contains('\r')
    {
        return Err(IdentityError::InvalidInput);
    }
    let _ = parse_evm_address_bytes(params.address)?;
    let issued_str = format_utc_rfc3339(params.issued_at);
    let expires_str = format_utc_rfc3339(params.expires_at);
    Ok(format!(
        "{domain} wants you to sign in with your Ethereum account:\n\
         {address}\n\n\
         {statement}\n\n\
         URI: {uri}\n\
         Version: 1\n\
         Chain ID: {chain_id}\n\
         Nonce: {nonce}\n\
         Issued At: {issued_str}\n\
         Expiration Time: {expires_str}\n\
         Request ID: {request_id}",
        domain = params.domain,
        address = params.address,
        statement = params.statement,
        uri = params.uri,
        chain_id = params.chain_id,
        nonce = params.nonce,
        request_id = params.request_id,
    ))
}

pub fn keccak256(bytes: &[u8]) -> [u8; 32] {
    let mut hasher = Keccak256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    out
}

pub fn eip191_personal_sign_hash(message: &[u8]) -> [u8; 32] {
    let prefix = format!("\x19Ethereum Signed Message:\n{}", message.len());
    let mut buf = Vec::with_capacity(prefix.len() + message.len());
    buf.extend_from_slice(prefix.as_bytes());
    buf.extend_from_slice(message);
    keccak256(&buf)
}

fn parse_evm_address_bytes(address: &str) -> Result<[u8; 20], IdentityError> {
    let raw = address
        .strip_prefix("0x")
        .ok_or(IdentityError::InvalidInput)?;
    if raw.len() != 40 || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(IdentityError::InvalidInput);
    }
    let mut out = [0u8; 20];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = u8::from_str_radix(&raw[i * 2..i * 2 + 2], 16)
            .map_err(|_| IdentityError::InvalidInput)?;
    }
    Ok(out)
}

fn verifying_key_to_evm_address(vk: &K256VerifyingKey) -> [u8; 20] {
    let encoded = vk.to_encoded_point(false);
    let pubkey_bytes = encoded.as_bytes();
    let hash = keccak256(&pubkey_bytes[1..65]);
    let mut addr = [0u8; 20];
    addr.copy_from_slice(&hash[12..32]);
    addr
}

pub struct SiweVerifyParams<'a> {
    pub message: &'a str,
    pub signature: &'a [u8],
    pub expected_address: &'a str,
    pub expected_domain: &'a str,
    pub expected_uri: &'a str,
    pub expected_chain_id: u64,
    pub expected_nonce: &'a str,
    pub expected_request_id: &'a str,
    pub now_secs: u64,
}

pub fn verify_siwe_signature(
    params: &SiweVerifyParams<'_>,
) -> Result<VerifiedSiweProof, IdentityError> {
    let expected_addr = parse_evm_address_bytes(params.expected_address)?;
    let lines: Vec<&str> = params.message.split('\n').collect();
    if lines.len() != 12 {
        return Err(IdentityError::FieldMismatch);
    }
    let expected_header = format!(
        "{} wants you to sign in with your Ethereum account:",
        params.expected_domain
    );
    if lines[0] != expected_header || !lines[2].is_empty() || !lines[4].is_empty() {
        return Err(IdentityError::FieldMismatch);
    }
    let msg_addr = parse_evm_address_bytes(lines[1])?;
    if !ct_eq(&msg_addr, &expected_addr) {
        return Err(IdentityError::AddressMismatch);
    }

    let uri = lines[5]
        .strip_prefix("URI: ")
        .ok_or(IdentityError::FieldMismatch)?;
    let version = lines[6]
        .strip_prefix("Version: ")
        .ok_or(IdentityError::FieldMismatch)?;
    let chain_id: u64 = lines[7]
        .strip_prefix("Chain ID: ")
        .ok_or(IdentityError::FieldMismatch)?
        .parse()
        .map_err(|_| IdentityError::FieldMismatch)?;
    let nonce = lines[8]
        .strip_prefix("Nonce: ")
        .ok_or(IdentityError::FieldMismatch)?;
    let issued_str = lines[9]
        .strip_prefix("Issued At: ")
        .ok_or(IdentityError::FieldMismatch)?;
    let expires_str = lines[10]
        .strip_prefix("Expiration Time: ")
        .ok_or(IdentityError::FieldMismatch)?;
    let request_id = lines[11]
        .strip_prefix("Request ID: ")
        .ok_or(IdentityError::FieldMismatch)?;

    if uri != params.expected_uri
        || version != "1"
        || chain_id != params.expected_chain_id
        || nonce != params.expected_nonce
        || request_id != params.expected_request_id
    {
        return Err(IdentityError::FieldMismatch);
    }

    let issued_at =
        parse_rfc3339_utc_seconds(issued_str).map_err(|_| IdentityError::FieldMismatch)?;
    let expires_at =
        parse_rfc3339_utc_seconds(expires_str).map_err(|_| IdentityError::FieldMismatch)?;
    if expires_at < issued_at {
        return Err(IdentityError::InvalidTimeBounds);
    }
    if params.now_secs < issued_at {
        return Err(IdentityError::NotYetValid);
    }
    if params.now_secs > expires_at {
        return Err(IdentityError::Expired);
    }

    if params.signature.len() != 65 {
        return Err(IdentityError::InvalidSignature);
    }
    let rec_byte = match params.signature[64] {
        0 | 27 => 0u8,
        1 | 28 => 1u8,
        _ => return Err(IdentityError::InvalidSignature),
    };
    let sig = K256Signature::from_slice(&params.signature[..64])
        .map_err(|_| IdentityError::InvalidSignature)?;
    if sig.normalize_s().is_some() {
        return Err(IdentityError::InvalidSignature);
    }
    let rec_id = RecoveryId::from_byte(rec_byte).ok_or(IdentityError::InvalidSignature)?;
    let digest = eip191_personal_sign_hash(params.message.as_bytes());
    let recovered = K256VerifyingKey::recover_from_prehash(&digest, &sig, rec_id)
        .map_err(|_| IdentityError::InvalidSignature)?;
    let recovered_addr = verifying_key_to_evm_address(&recovered);
    if !ct_eq(&recovered_addr, &expected_addr) {
        return Err(IdentityError::AddressMismatch);
    }

    Ok(VerifiedSiweProof {
        address_lower: params.expected_address.to_ascii_lowercase(),
        chain_id,
        nonce: nonce.to_owned(),
        request_id: request_id.to_owned(),
        message_digest: digest,
        expires_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::sign_local_challenge;

    fn test_g_address(secret: &[u8; 32]) -> String {
        let sk = SigningKey::from_bytes(secret);
        StrkeyPublicKey(sk.verifying_key().to_bytes()).to_string()
    }

    fn sign_sep10_as_client(
        unsigned_xdr: &str,
        client_secret: &[u8; 32],
        passphrase: &str,
    ) -> String {
        let limits = Limits::len(MAX_CHALLENGE_XDR_BYTES);
        let mut env =
            TransactionEnvelope::from_xdr_base64(unsigned_xdr, limits.clone()).expect("decode");
        if let TransactionEnvelope::Tx(ref mut v1) = env {
            let hash = tx_signature_hash(&v1.tx, passphrase).expect("hash");
            let client_sk = SigningKey::from_bytes(client_secret);
            let ds = sign_ed25519(&client_sk, &hash).expect("sign");
            let mut sigs = v1.signatures.to_vec();
            sigs.push(ds);
            v1.signatures = sigs.try_into().expect("sigs");
        }
        env.to_xdr_base64(limits).expect("encode")
    }

    #[test]
    fn sep10_valid_and_negative_vectors() {
        let server_secret = [0x11u8; 32];
        let client_secret = [0x22u8; 32];
        let other_secret = [0x33u8; 32];
        let server_pub = SigningKey::from_bytes(&server_secret)
            .verifying_key()
            .to_bytes();
        let client_g = test_g_address(&client_secret);
        let nonce = [0x44u8; 32];
        let issued = 1_797_600_000u64;
        let expires = issued + 120;

        let ch = build_sep10_challenge(&Sep10ChallengeParams {
            server_secret: &server_secret,
            client_account: &client_g,
            domain: "orbitra.79-137-204-191.nip.io",
            home_domain: "orbitra.79-137-204-191.nip.io",
            purpose: ChallengePurpose::Login,
            nonce: &nonce,
            issued_at: issued,
            expires_at: expires,
            network_passphrase: STELLAR_TESTNET_PASSPHRASE,
        })
        .expect("build challenge");

        let signed = sign_sep10_as_client(
            &ch.unsigned_xdr_b64,
            &client_secret,
            STELLAR_TESTNET_PASSPHRASE,
        );
        let ok = verify_sep10_response(&Sep10VerifyParams {
            signed_xdr_b64: &signed,
            expected_challenge_xdr_b64: &ch.unsigned_xdr_b64,
            expected_server_pubkey: &server_pub,
            expected_client_account: &client_g,
            expected_domain: "orbitra.79-137-204-191.nip.io",
            expected_home_domain: "orbitra.79-137-204-191.nip.io",
            expected_purpose: ChallengePurpose::Login,
            network_passphrase: STELLAR_TESTNET_PASSPHRASE,
            now_secs: issued + 10,
        })
        .expect("valid sep10");
        assert_eq!(ok.client_account, client_g);
        assert_eq!(ok.tx_hash, ch.tx_hash);

        // Reject wrong signer
        let wrong_sig = sign_sep10_as_client(
            &ch.unsigned_xdr_b64,
            &other_secret,
            STELLAR_TESTNET_PASSPHRASE,
        );
        assert_eq!(
            verify_sep10_response(&Sep10VerifyParams {
                signed_xdr_b64: &wrong_sig,
                expected_challenge_xdr_b64: &ch.unsigned_xdr_b64,
                expected_server_pubkey: &server_pub,
                expected_client_account: &client_g,
                expected_domain: "orbitra.79-137-204-191.nip.io",
                expected_home_domain: "orbitra.79-137-204-191.nip.io",
                expected_purpose: ChallengePurpose::Login,
                network_passphrase: STELLAR_TESTNET_PASSPHRASE,
                now_secs: issued + 10,
            })
            .unwrap_err(),
            IdentityError::MissingSignature
        );

        // Reject missing client signature
        assert_eq!(
            verify_sep10_response(&Sep10VerifyParams {
                signed_xdr_b64: &ch.unsigned_xdr_b64,
                expected_challenge_xdr_b64: &ch.unsigned_xdr_b64,
                expected_server_pubkey: &server_pub,
                expected_client_account: &client_g,
                expected_domain: "orbitra.79-137-204-191.nip.io",
                expected_home_domain: "orbitra.79-137-204-191.nip.io",
                expected_purpose: ChallengePurpose::Login,
                network_passphrase: STELLAR_TESTNET_PASSPHRASE,
                now_secs: issued + 10,
            })
            .unwrap_err(),
            IdentityError::InvalidSignature
        );

        // Reject wrong network passphrase
        assert_eq!(
            verify_sep10_response(&Sep10VerifyParams {
                signed_xdr_b64: &signed,
                expected_challenge_xdr_b64: &ch.unsigned_xdr_b64,
                expected_server_pubkey: &server_pub,
                expected_client_account: &client_g,
                expected_domain: "orbitra.79-137-204-191.nip.io",
                expected_home_domain: "orbitra.79-137-204-191.nip.io",
                expected_purpose: ChallengePurpose::Login,
                network_passphrase: "Public Global Stellar Network ; September 2015",
                now_secs: issued + 10,
            })
            .unwrap_err(),
            IdentityError::MissingSignature
        );

        // Reject wrong purpose
        assert_eq!(
            verify_sep10_response(&Sep10VerifyParams {
                signed_xdr_b64: &signed,
                expected_challenge_xdr_b64: &ch.unsigned_xdr_b64,
                expected_server_pubkey: &server_pub,
                expected_client_account: &client_g,
                expected_domain: "orbitra.79-137-204-191.nip.io",
                expected_home_domain: "orbitra.79-137-204-191.nip.io",
                expected_purpose: ChallengePurpose::Register,
                network_passphrase: STELLAR_TESTNET_PASSPHRASE,
                now_secs: issued + 10,
            })
            .unwrap_err(),
            IdentityError::InvalidOperations
        );

        // Reject expired challenge
        assert_eq!(
            verify_sep10_response(&Sep10VerifyParams {
                signed_xdr_b64: &signed,
                expected_challenge_xdr_b64: &ch.unsigned_xdr_b64,
                expected_server_pubkey: &server_pub,
                expected_client_account: &client_g,
                expected_domain: "orbitra.79-137-204-191.nip.io",
                expected_home_domain: "orbitra.79-137-204-191.nip.io",
                expected_purpose: ChallengePurpose::Login,
                network_passphrase: STELLAR_TESTNET_PASSPHRASE,
                now_secs: expires + 1,
            })
            .unwrap_err(),
            IdentityError::Expired
        );

        // Reject legacy ORBITRA-LOCAL-PROOF-V1 hash
        let legacy_proof = sign_local_challenge(&client_g, &ch.unsigned_xdr_b64);
        assert_eq!(
            verify_sep10_response(&Sep10VerifyParams {
                signed_xdr_b64: &legacy_proof,
                expected_challenge_xdr_b64: &ch.unsigned_xdr_b64,
                expected_server_pubkey: &server_pub,
                expected_client_account: &client_g,
                expected_domain: "orbitra.79-137-204-191.nip.io",
                expected_home_domain: "orbitra.79-137-204-191.nip.io",
                expected_purpose: ChallengePurpose::Login,
                network_passphrase: STELLAR_TESTNET_PASSPHRASE,
                now_secs: issued + 10,
            })
            .unwrap_err(),
            IdentityError::InvalidXdr
        );

        // Reject tampered sequence number
        let limits = Limits::len(MAX_CHALLENGE_XDR_BYTES);
        let mut tampered_env =
            TransactionEnvelope::from_xdr_base64(&signed, limits.clone()).unwrap();
        if let TransactionEnvelope::Tx(ref mut v1) = tampered_env {
            v1.tx.seq_num = SequenceNumber(1);
        }
        let tampered_b64 = tampered_env.to_xdr_base64(limits).unwrap();
        assert_eq!(
            verify_sep10_response(&Sep10VerifyParams {
                signed_xdr_b64: &tampered_b64,
                expected_challenge_xdr_b64: &ch.unsigned_xdr_b64,
                expected_server_pubkey: &server_pub,
                expected_client_account: &client_g,
                expected_domain: "orbitra.79-137-204-191.nip.io",
                expected_home_domain: "orbitra.79-137-204-191.nip.io",
                expected_purpose: ChallengePurpose::Login,
                network_passphrase: STELLAR_TESTNET_PASSPHRASE,
                now_secs: issued + 10,
            })
            .unwrap_err(),
            IdentityError::EnvelopeMismatch
        );
    }

    #[test]
    fn siwe_valid_and_negative_vectors() {
        let sk = k256::ecdsa::SigningKey::from_bytes((&[0x55u8; 32]).into()).expect("k256 key");
        let addr_bytes = verifying_key_to_evm_address(sk.verifying_key());
        let addr_hex = format!(
            "0x{}",
            addr_bytes
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        );
        let other_addr = "0x000000000000000000000000000000000000dead";
        let issued = 1_797_600_000u64;
        let expires = issued + 120;

        let msg = format_siwe_message(&SiweMessageParams {
            domain: "orbitra.79-137-204-191.nip.io",
            address: &addr_hex,
            statement: "Link this Ethereum Sepolia EOA to your Tallyrail treasury.",
            uri: "https://orbitra.79-137-204-191.nip.io",
            chain_id: SEPOLIA_CHAIN_ID,
            nonce: "abcdef1234567890",
            issued_at: issued,
            expires_at: expires,
            request_id: "LINK_ACCOUNT:org-1:tr-1",
        })
        .expect("format siwe");

        let digest = eip191_personal_sign_hash(msg.as_bytes());
        let (sig, rec_id) = sk
            .sign_prehash_recoverable(&digest)
            .expect("sign recoverable");
        let mut sig65 = [0u8; 65];
        sig65[..64].copy_from_slice(&sig.to_bytes());
        sig65[64] = rec_id.to_byte() + 27;

        let verified = verify_siwe_signature(&SiweVerifyParams {
            message: &msg,
            signature: &sig65,
            expected_address: &addr_hex,
            expected_domain: "orbitra.79-137-204-191.nip.io",
            expected_uri: "https://orbitra.79-137-204-191.nip.io",
            expected_chain_id: SEPOLIA_CHAIN_ID,
            expected_nonce: "abcdef1234567890",
            expected_request_id: "LINK_ACCOUNT:org-1:tr-1",
            now_secs: issued + 5,
        })
        .expect("valid siwe");
        assert_eq!(verified.address_lower, addr_hex);
        assert_eq!(verified.chain_id, SEPOLIA_CHAIN_ID);

        // Reject wrong address
        assert_eq!(
            verify_siwe_signature(&SiweVerifyParams {
                message: &msg,
                signature: &sig65,
                expected_address: other_addr,
                expected_domain: "orbitra.79-137-204-191.nip.io",
                expected_uri: "https://orbitra.79-137-204-191.nip.io",
                expected_chain_id: SEPOLIA_CHAIN_ID,
                expected_nonce: "abcdef1234567890",
                expected_request_id: "LINK_ACCOUNT:org-1:tr-1",
                now_secs: issued + 5,
            })
            .unwrap_err(),
            IdentityError::AddressMismatch
        );

        // Reject wrong chain id
        assert_eq!(
            verify_siwe_signature(&SiweVerifyParams {
                message: &msg,
                signature: &sig65,
                expected_address: &addr_hex,
                expected_domain: "orbitra.79-137-204-191.nip.io",
                expected_uri: "https://orbitra.79-137-204-191.nip.io",
                expected_chain_id: 1,
                expected_nonce: "abcdef1234567890",
                expected_request_id: "LINK_ACCOUNT:org-1:tr-1",
                now_secs: issued + 5,
            })
            .unwrap_err(),
            IdentityError::FieldMismatch
        );

        // Reject expired
        assert_eq!(
            verify_siwe_signature(&SiweVerifyParams {
                message: &msg,
                signature: &sig65,
                expected_address: &addr_hex,
                expected_domain: "orbitra.79-137-204-191.nip.io",
                expected_uri: "https://orbitra.79-137-204-191.nip.io",
                expected_chain_id: SEPOLIA_CHAIN_ID,
                expected_nonce: "abcdef1234567890",
                expected_request_id: "LINK_ACCOUNT:org-1:tr-1",
                now_secs: expires + 1,
            })
            .unwrap_err(),
            IdentityError::Expired
        );

        // Reject invalid recovery byte
        let mut bad_v = sig65;
        bad_v[64] = 29;
        assert_eq!(
            verify_siwe_signature(&SiweVerifyParams {
                message: &msg,
                signature: &bad_v,
                expected_address: &addr_hex,
                expected_domain: "orbitra.79-137-204-191.nip.io",
                expected_uri: "https://orbitra.79-137-204-191.nip.io",
                expected_chain_id: SEPOLIA_CHAIN_ID,
                expected_nonce: "abcdef1234567890",
                expected_request_id: "LINK_ACCOUNT:org-1:tr-1",
                now_secs: issued + 5,
            })
            .unwrap_err(),
            IdentityError::InvalidSignature
        );
    }
}
