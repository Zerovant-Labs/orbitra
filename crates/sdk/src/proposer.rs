//! D-079(c): an agent that proposed a transfer authorizes its `reserve`. The key stays with the
//! caller: the SDK checks what is being authorized and hands a 32 byte hash to the caller's signer.

use std::collections::BTreeMap;

use crate::json::{self, Value};
use crate::{
    validate_path_segment, Client, HttpMethod, MutationHeaders, OrbitraError, Response, Transport,
};
use stellar_xdr::curr::{
    HashIdPreimage, Limits, PublicKey, ReadXdr, ScAddress, ScVal, SorobanAuthorizedFunction,
};

const TESTNET_PASSPHRASE: &[u8] = b"Test SDF Network ; September 2015";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProposerAuthorization {
    pub intent_id: String,
    pub digest: String,
    pub proposer: String,
    pub operator: String,
    pub contract: String,
    /// Base64 `HashIDPreimage`; sign the SHA-256 of its bytes.
    pub preimage: String,
    pub expires_at: String,
    pub signed: bool,
}

fn refused(what: &str) -> OrbitraError {
    let mut error = crate::fallback_error_for_status(422);
    error.message = format!("Refusing to sign: {what}.");
    OrbitraError::new(422, error)
}

/// `ORBITRA/INTENT/1` digest of the `BoundIntent` argument of `reserve`.
fn argument_digest(arg: &ScVal) -> Option<[u8; 32]> {
    let ScVal::Map(Some(map)) = arg else {
        return None;
    };
    if map.0.len() != 22 {
        return None;
    }
    let get = |name: &str| {
        map.0
            .iter()
            .find(|e| matches!(&e.key, ScVal::Symbol(s) if s.0.as_slice() == name.as_bytes()))
            .map(|e| &e.val)
    };
    let bytes = |name| match get(name)? {
        ScVal::Bytes(b) => Some(b.0.to_vec()),
        _ => None,
    };
    let text = |name| String::from_utf8(bytes(name)?).ok();
    let u32_ = |name| match get(name)? {
        ScVal::U32(v) => Some(*v),
        _ => None,
    };
    let u64_ = |name| match get(name)? {
        ScVal::U64(v) => Some(*v),
        _ => None,
    };
    let i128_ = |name| match get(name)? {
        ScVal::I128(v) => Some(i128::from(v.hi) << 64 | i128::from(v.lo)),
        _ => None,
    };
    let address = |name| match get(name)? {
        ScVal::Address(ScAddress::Contract(id)) => {
            Some(stellar_strkey::Contract(id.0 .0).to_string())
        }
        ScVal::Address(ScAddress::Account(a)) => {
            let PublicKey::PublicKeyTypeEd25519(key) = &a.0;
            Some(stellar_strkey::ed25519::PublicKey(key.0).to_string())
        }
        _ => None,
    };
    let intent = orbitra_rail_common::BoundIntent {
        epoch: bytes("epoch")?.try_into().ok()?,
        org: bytes("org")?.try_into().ok()?,
        treasury: address("treasury")?,
        network_hash: bytes("network_hash")?.try_into().ok()?,
        version: u32_("version")?,
        policy_hash: bytes("policy_hash")?.try_into().ok()?,
        proposer: address("proposer")?,
        grant_id: bytes("grant_id")?.try_into().ok()?,
        route: u32_("route")?,
        chain_id: u64_("chain_id")?,
        source_asset: text("source_asset")?,
        destination_asset: text("destination_asset")?,
        gross: i128_("gross")?,
        beneficiary: bytes("beneficiary")?.try_into().ok()?,
        action: u32_("action")?,
        handler: bytes("handler")?.try_into().ok()?,
        minimum: i128_("minimum")?,
        fee_cap: i128_("fee_cap")?,
        native_cap: i128_("native_cap")?,
        quote_hash: bytes("quote_hash")?.try_into().ok()?,
        nonce: bytes("nonce")?.try_into().ok()?,
        deadline: u64_("deadline")?,
    };
    orbitra_domain::intent::digest_common_intent(&intent).ok()
}

/// The hash to sign, only when the preimage authorizes nothing but `reserve` of the intent with
/// `digest` (`0x` hex) on your treasury contract on Stellar testnet.
pub fn reserve_signing_hash(
    preimage: &str,
    treasury_contract: &str,
    digest: &str,
) -> Result<[u8; 32], OrbitraError> {
    let limits = Limits::len(64 * 1024);
    let parsed = HashIdPreimage::from_xdr_base64(preimage, limits.clone())
        .map_err(|_| refused("unreadable preimage"))?;
    let HashIdPreimage::SorobanAuthorization(p) = &parsed else {
        return Err(refused("not a Soroban authorization"));
    };
    if p.network_id.0 != orbitra_domain::intent::sha256(TESTNET_PASSPHRASE) {
        return Err(refused("wrong network"));
    }
    let SorobanAuthorizedFunction::ContractFn(call) = &p.invocation.function else {
        return Err(refused("not a contract call"));
    };
    let want = stellar_strkey::Contract::from_string(treasury_contract)
        .map_err(|_| refused("invalid treasury contract"))?;
    if !matches!(&call.contract_address, ScAddress::Contract(id) if id.0 .0 == want.0)
        || call.function_name.0.as_slice() != b"reserve"
        || !p.invocation.sub_invocations.is_empty()
    {
        return Err(refused("not reserve on your treasury contract"));
    }
    let [_, intent] = call.args.as_slice() else {
        return Err(refused("unexpected arguments"));
    };
    let got = argument_digest(intent).ok_or_else(|| refused("unreadable intent"))?;
    let got: String = got.iter().map(|b| format!("{b:02x}")).collect();
    if digest.strip_prefix("0x") != Some(got.as_str()) {
        return Err(refused("the arguments describe another intent"));
    }
    use stellar_xdr::curr::WriteXdr;
    let raw = parsed
        .to_xdr(limits)
        .map_err(|_| refused("unreadable preimage"))?;
    Ok(orbitra_domain::intent::sha256(&raw))
}

fn text(map: &mut BTreeMap<String, Value>, key: &str) -> Result<String, OrbitraError> {
    match map.remove(key) {
        Some(Value::Str(s)) => Ok(s),
        _ => Err(refused("malformed response")),
    }
}

fn decode(raw: &str) -> Result<ProposerAuthorization, OrbitraError> {
    let Value::Object(mut m) = json::parse(raw)? else {
        return Err(refused("malformed response"));
    };
    Ok(ProposerAuthorization {
        intent_id: text(&mut m, "intentId")?,
        digest: text(&mut m, "digest")?,
        proposer: text(&mut m, "proposer")?,
        operator: text(&mut m, "operator")?,
        contract: text(&mut m, "contract")?,
        preimage: text(&mut m, "preimage")?,
        expires_at: text(&mut m, "expiresAt")?,
        signed: matches!(m.remove("signed"), Some(Value::Bool(true))),
    })
}

fn base64(bytes: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in bytes.chunks(3) {
        let n = c
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
        for i in 0..4 {
            out.push(if i <= c.len() {
                char::from(T[(n >> (18 - 6 * i) & 63) as usize])
            } else {
                '='
            });
        }
    }
    out
}

impl<T: Transport> Client<T> {
    /// Without `signature`: what to sign. With the proposer's 64 byte ed25519 signature: stores it.
    pub fn proposer_authorization(
        &self,
        intent_id: &str,
        digest: &str,
        signature: Option<&[u8; 64]>,
        headers: &MutationHeaders,
    ) -> Result<Response<ProposerAuthorization>, OrbitraError> {
        let iid = validate_path_segment("intentId", intent_id)?;
        let path = format!("/api/v1/intents/{iid}/proposer-authorization");
        // `digest` is checked hex and base64 needs no JSON escaping.
        if !digest.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Err(refused("invalid digest"));
        }
        let extra =
            signature.map_or_else(String::new, |s| format!(r#","signature":"{}""#, base64(s)));
        let body = format!(r#"{{"digest":"{digest}"{extra}}}"#);
        let res = self.execute_raw(
            HttpMethod::Post,
            &path,
            &[],
            Some(headers),
            Some(body),
            false,
        )?;
        Ok(Response {
            http_status: res.status,
            body: decode(&res.body)?,
        })
    }

    /// Authorize `reserve` for your own proposal. `sign` receives the hash and returns the
    /// signature; the two header sets need different idempotency keys.
    pub fn authorize_reserve(
        &self,
        intent_id: &str,
        digest: &str,
        treasury_contract: &str,
        sign: impl FnOnce(&[u8; 32]) -> [u8; 64],
        issue_headers: &MutationHeaders,
        sign_headers: &MutationHeaders,
    ) -> Result<Response<ProposerAuthorization>, OrbitraError> {
        let issued = self.proposer_authorization(intent_id, digest, None, issue_headers)?;
        if issued.body.digest != digest {
            return Err(refused("the server answered for another digest"));
        }
        if issued.body.signed {
            return Ok(issued);
        }
        let hash = reserve_signing_hash(&issued.body.preimage, treasury_contract, digest)?;
        self.proposer_authorization(intent_id, digest, Some(&sign(&hash)), sign_headers)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stellar_xdr::curr::{
        AccountId, ContractId, Hash, HashIdPreimageSorobanAuthorization, Int128Parts,
        InvokeContractArgs, ScBytes, ScMap, ScMapEntry, ScSymbol, SorobanAuthorizedInvocation,
        Uint256, VecM, WriteXdr,
    };

    /// The encoding the API produces (`rails::encode_bound_intent_scval`): 22 sorted fields.
    fn intent_arg(contract: [u8; 32], gross: i128) -> ScVal {
        let sym = |s: &str| ScVal::Symbol(ScSymbol(s.try_into().unwrap()));
        let b = |v: &[u8]| ScVal::Bytes(ScBytes(v.to_vec().try_into().unwrap()));
        let amount = |v: i128| {
            ScVal::I128(Int128Parts {
                hi: (v >> 64) as i64,
                lo: v as u64,
            })
        };
        let account = ScVal::Address(ScAddress::Account(AccountId(
            PublicKey::PublicKeyTypeEd25519(Uint256([9; 32])),
        )));
        let treasury = ScVal::Address(ScAddress::Contract(ContractId(Hash(contract))));
        let fields = [
            ("action", ScVal::U32(1)),
            ("beneficiary", b(&[5; 20])),
            ("chain_id", ScVal::U64(11_155_111)),
            ("deadline", ScVal::U64(1_800_000_000)),
            ("destination_asset", b(b"usdc:sepolia")),
            ("epoch", b(&[1; 32])),
            ("fee_cap", amount(100)),
            ("grant_id", b(&[0; 32])),
            ("gross", amount(gross)),
            ("handler", b(&[4; 20])),
            ("minimum", amount(90)),
            ("native_cap", amount(0)),
            ("network_hash", b(&[2; 32])),
            ("nonce", b(&[3; 32])),
            ("org", b(&[6; 16])),
            ("policy_hash", b(&[7; 32])),
            ("proposer", account),
            ("quote_hash", b(&[8; 32])),
            ("route", ScVal::U32(1)),
            ("source_asset", b(b"usdc:stellar")),
            ("treasury", treasury),
            ("version", ScVal::U32(1)),
        ];
        let entries: Vec<ScMapEntry> = fields
            .into_iter()
            .map(|(k, val)| ScMapEntry { key: sym(k), val })
            .collect();
        ScVal::Map(Some(ScMap(entries.try_into().unwrap())))
    }

    fn preimage(contract: [u8; 32], function: &str, network: &[u8], gross: i128) -> String {
        let args = vec![ScVal::Void, intent_arg(contract, gross)];
        HashIdPreimage::SorobanAuthorization(HashIdPreimageSorobanAuthorization {
            network_id: Hash(orbitra_domain::intent::sha256(network)),
            nonce: 1,
            signature_expiration_ledger: 2,
            invocation: SorobanAuthorizedInvocation {
                function: SorobanAuthorizedFunction::ContractFn(InvokeContractArgs {
                    contract_address: ScAddress::Contract(ContractId(Hash(contract))),
                    function_name: ScSymbol(function.try_into().unwrap()),
                    args: args.try_into().unwrap(),
                }),
                sub_invocations: VecM::default(),
            },
        })
        .to_xdr_base64(Limits::none())
        .unwrap()
    }

    #[test]
    fn signs_only_reserve_of_the_expected_intent_contract_and_network() {
        let id = [7u8; 32];
        let contract = stellar_strkey::Contract(id).to_string();
        let ok = preimage(id, "reserve", TESTNET_PASSPHRASE, 1_000);
        let digest: String = argument_digest(&intent_arg(id, 1_000))
            .unwrap()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let digest = format!("0x{digest}");
        assert!(reserve_signing_hash(&ok, &contract, &digest).is_ok());
        // Shared with packages/sdk/test/verify.test.ts.
        println!("{contract}\n{ok}\n{digest}");
        for bad in [
            preimage([8u8; 32], "reserve", TESTNET_PASSPHRASE, 1_000),
            preimage(id, "dispatch", TESTNET_PASSPHRASE, 1_000),
            preimage(id, "reserve", TESTNET_PASSPHRASE, 1_001),
            preimage(
                id,
                "reserve",
                b"Public Global Stellar Network ; September 2015",
                1_000,
            ),
            "AAAA".to_owned(),
        ] {
            assert!(reserve_signing_hash(&bad, &contract, &digest).is_err());
        }
        assert_eq!(base64(b"ab"), "YWI=");
    }
}
