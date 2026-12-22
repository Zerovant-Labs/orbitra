//! D-079(c): an agent that proposed a transfer authorizes its `reserve`. The key stays with the
//! caller: the SDK checks what is being authorized and hands a 32 byte hash to the caller's signer.

use std::collections::BTreeMap;

use crate::json::{self, Value};
use crate::{
    validate_path_segment, Client, HttpMethod, MutationHeaders, OrbitraError, Response, Transport,
};
use stellar_xdr::curr::{HashIdPreimage, Limits, ReadXdr, ScAddress, SorobanAuthorizedFunction};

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

/// The hash to sign, only when the preimage authorizes nothing but `reserve` on your treasury
/// contract on Stellar testnet. It does not check which intent the arguments describe.
pub fn reserve_signing_hash(
    preimage: &str,
    treasury_contract: &str,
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
        let hash = reserve_signing_hash(&issued.body.preimage, treasury_contract)?;
        self.proposer_authorization(intent_id, digest, Some(&sign(&hash)), sign_headers)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stellar_xdr::curr::{
        ContractId, Hash, HashIdPreimageSorobanAuthorization, InvokeContractArgs, ScSymbol,
        SorobanAuthorizedInvocation, VecM, WriteXdr,
    };

    fn preimage(contract: [u8; 32], function: &str, network: &[u8]) -> String {
        HashIdPreimage::SorobanAuthorization(HashIdPreimageSorobanAuthorization {
            network_id: Hash(orbitra_domain::intent::sha256(network)),
            nonce: 1,
            signature_expiration_ledger: 2,
            invocation: SorobanAuthorizedInvocation {
                function: SorobanAuthorizedFunction::ContractFn(InvokeContractArgs {
                    contract_address: ScAddress::Contract(ContractId(Hash(contract))),
                    function_name: ScSymbol(function.try_into().unwrap()),
                    args: VecM::default(),
                }),
                sub_invocations: VecM::default(),
            },
        })
        .to_xdr_base64(Limits::none())
        .unwrap()
    }

    #[test]
    fn signs_only_reserve_on_the_expected_contract_and_network() {
        let id = [7u8; 32];
        let contract = stellar_strkey::Contract(id).to_string();
        let ok = preimage(id, "reserve", TESTNET_PASSPHRASE);
        assert!(reserve_signing_hash(&ok, &contract).is_ok());
        for bad in [
            preimage([8u8; 32], "reserve", TESTNET_PASSPHRASE),
            preimage(id, "dispatch", TESTNET_PASSPHRASE),
            preimage(
                id,
                "reserve",
                b"Public Global Stellar Network ; September 2015",
            ),
            "AAAA".to_owned(),
        ] {
            assert!(reserve_signing_hash(&bad, &contract).is_err());
        }
        assert_eq!(base64(b"ab"), "YWI=");
    }
}
