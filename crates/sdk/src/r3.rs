use std::collections::BTreeMap;

use crate::json::{self, Value};
use crate::{
    validate_path_segment, Client, HttpMethod, HttpRequest, HttpResponse, MutationHeaders,
    OrbitraError, Response, Transport,
};
use orbitra_rail_common::{
    Challenge, Identity, NetworkId, Phase, Prepared, Role, TreasuryGrantRole, TreasuryMember,
    TreasuryMemberChange, TreasuryMemberInput, TreasuryMemberState, User,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct R3AuthResult {
    pub status: u16,
    pub identity: Identity,
    pub csrf_token: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InvitationSummary {
    pub id: String,
    pub org_id: String,
    pub wallet: String,
    pub role: Role,
    pub expires_at: String,
    pub used_at: Option<String>,
    pub revoked_at: Option<String>,
    pub created_at: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CreatedInvitation {
    pub invitation: InvitationSummary,
    pub token: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PreparationDetail {
    pub id: String,
    pub org_id: String,
    pub treasury_id: String,
    pub subject_id: String,
    pub phase: Phase,
    pub network: NetworkId,
    pub signer: String,
    pub unsigned: String,
    pub digest: String,
    pub status: String,
    pub expires_at: String,
    pub tx_hash: Option<String>,
    pub closed: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BroadcastResponse {
    pub preparation_id: String,
    pub tx_hash: String,
    pub status: String,
    pub rpc_status: Option<String>,
    pub next_step: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RegisterChallengeRequest {
    pub wallet: String,
    pub org_name: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RegisterVerifyRequest {
    pub challenge_id: String,
    pub signature: String,
    pub org_name: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InviteChallengeRequest {
    pub org_id: String,
    pub wallet: String,
    pub invite_token: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InviteAcceptRequest {
    pub challenge_id: String,
    pub signature: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CreateInvitationRequest {
    pub wallet: String,
    pub role: Role,
    pub expires_at: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BroadcastRequest {
    pub signed_tx_xdr: String,
    pub network: NetworkId,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PrepareFundingRequest {
    pub network: NetworkId,
    pub asset: String,
    pub amount: String,
    pub signer: String,
    pub until: Option<String>,
}

fn role_to_str(role: &Role) -> &'static str {
    match role {
        Role::Public => "PUBLIC",
        Role::Admin => "ADMIN",
        Role::Operator => "OPERATOR",
        Role::Auditor => "AUDITOR",
        Role::Developer => "DEVELOPER",
        Role::Agent => "AGENT",
    }
}

fn str_to_role(s: &str) -> Result<Role, OrbitraError> {
    match s {
        "PUBLIC" => Ok(Role::Public),
        "ADMIN" => Ok(Role::Admin),
        "OPERATOR" => Ok(Role::Operator),
        "AUDITOR" => Ok(Role::Auditor),
        "DEVELOPER" => Ok(Role::Developer),
        "AGENT" => Ok(Role::Agent),
        _ => Err(OrbitraError::invalid_request("Unknown Role value.")),
    }
}

fn network_to_str(net: &NetworkId) -> &'static str {
    match net {
        NetworkId::StellarTestnet => "stellar:testnet",
        NetworkId::Eip15511155111 => "eip155:11155111",
    }
}

fn str_to_network(s: &str) -> Result<NetworkId, OrbitraError> {
    match s {
        "stellar:testnet" => Ok(NetworkId::StellarTestnet),
        "eip155:11155111" => Ok(NetworkId::Eip15511155111),
        _ => Err(OrbitraError::invalid_request("Unknown NetworkId value.")),
    }
}

fn str_to_phase(s: &str) -> Result<Phase, OrbitraError> {
    match s {
        "ACTIVATE" => Ok(Phase::Activate),
        "REVOKE" => Ok(Phase::Revoke),
        "PAUSE" => Ok(Phase::Pause),
        "RESUME" => Ok(Phase::Resume),
        "DELEGATE" => Ok(Phase::Delegate),
        "REMOVE" => Ok(Phase::Remove),
        "APPROVE" => Ok(Phase::Approve),
        "RESERVE" => Ok(Phase::Reserve),
        "DISPATCH" => Ok(Phase::Dispatch),
        "MINT" => Ok(Phase::Mint),
        "DEPOSIT" => Ok(Phase::Deposit),
        "RETRY" => Ok(Phase::Retry),
        "RECLAIM" => Ok(Phase::Reclaim),
        "VOID" => Ok(Phase::Void),
        "CREATE" => Ok(Phase::Create),
        _ => Err(OrbitraError::invalid_request("Unknown Phase value.")),
    }
}

fn obj_of(val: Value, label: &str) -> Result<BTreeMap<String, Value>, OrbitraError> {
    match val {
        Value::Object(m) => Ok(m),
        _ => Err(OrbitraError::invalid_request(format!(
            "Expected JSON object for {label}."
        ))),
    }
}

fn req_str(map: &mut BTreeMap<String, Value>, key: &str) -> Result<String, OrbitraError> {
    match map.remove(key) {
        Some(Value::Str(s)) => Ok(s),
        _ => Err(OrbitraError::invalid_request(format!(
            "Missing or invalid string field {key}."
        ))),
    }
}

fn opt_str(map: &mut BTreeMap<String, Value>, key: &str) -> Result<Option<String>, OrbitraError> {
    match map.remove(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Str(s)) => Ok(Some(s)),
        _ => Err(OrbitraError::invalid_request(format!(
            "Invalid optional string field {key}."
        ))),
    }
}

fn req_bool(map: &mut BTreeMap<String, Value>, key: &str) -> Result<bool, OrbitraError> {
    match map.remove(key) {
        Some(Value::Bool(b)) => Ok(b),
        _ => Err(OrbitraError::invalid_request(format!(
            "Missing or invalid bool field {key}."
        ))),
    }
}

fn decode_user_obj(v: Value) -> Result<User, OrbitraError> {
    let mut m = obj_of(v, "User")?;
    Ok(User {
        id: req_str(&mut m, "id")?,
        org_id: req_str(&mut m, "orgId")?,
        wallet: req_str(&mut m, "wallet")?,
        role: str_to_role(&req_str(&mut m, "role")?)?,
        enabled: req_bool(&mut m, "enabled")?,
    })
}

fn decode_invitation_obj(v: Value) -> Result<InvitationSummary, OrbitraError> {
    let mut m = obj_of(v, "InvitationSummary")?;
    Ok(InvitationSummary {
        id: req_str(&mut m, "id")?,
        org_id: req_str(&mut m, "orgId")?,
        wallet: req_str(&mut m, "wallet")?,
        role: str_to_role(&req_str(&mut m, "role")?)?,
        expires_at: req_str(&mut m, "expiresAt")?,
        used_at: opt_str(&mut m, "usedAt")?,
        revoked_at: opt_str(&mut m, "revokedAt")?,
        created_at: req_str(&mut m, "createdAt")?,
    })
}

fn decode_treasury_member_obj(v: Value) -> Result<TreasuryMember, OrbitraError> {
    let mut m = obj_of(v, "TreasuryMember")?;
    Ok(TreasuryMember {
        user_id: req_str(&mut m, "userId")?,
        role: match req_str(&mut m, "role")?.as_str() {
            "AUDITOR" => TreasuryGrantRole::Auditor,
            _ => {
                return Err(OrbitraError::invalid_request(
                    "Unknown TreasuryGrantRole value.",
                ))
            }
        },
    })
}

fn decode_treasury_member_change(raw: &str) -> Result<TreasuryMemberChange, OrbitraError> {
    let mut m = obj_of(json::parse(raw)?, "TreasuryMemberChange")?;
    Ok(TreasuryMemberChange {
        user_id: req_str(&mut m, "userId")?,
        role: match req_str(&mut m, "role")?.as_str() {
            "AUDITOR" => TreasuryMemberState::Auditor,
            "NONE" => TreasuryMemberState::None,
            _ => {
                return Err(OrbitraError::invalid_request(
                    "Unknown TreasuryMemberState value.",
                ))
            }
        },
        changed: m
            .contains_key("changed")
            .then(|| req_bool(&mut m, "changed"))
            .transpose()?,
    })
}

fn decode_broadcast_response(raw: &str) -> Result<BroadcastResponse, OrbitraError> {
    let mut m = obj_of(json::parse(raw)?, "BroadcastResponse")?;
    Ok(BroadcastResponse {
        preparation_id: req_str(&mut m, "preparationId")?,
        tx_hash: req_str(&mut m, "txHash")?,
        status: req_str(&mut m, "status")?,
        rpc_status: opt_str(&mut m, "rpcStatus")?,
        next_step: opt_str(&mut m, "nextStep")?,
    })
}

fn header_ci(headers: &BTreeMap<String, String>, key: &str) -> Option<String> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}

fn json_kv(out: &mut String, first: &mut bool, k: &str, v: &str) {
    if !*first {
        out.push(',');
    }
    *first = false;
    json::escape_string(k, out);
    out.push(':');
    json::escape_string(v, out);
}

impl<T: Transport> Client<T> {
    pub fn register_challenge(
        &self,
        req: &RegisterChallengeRequest,
    ) -> Result<Response<Challenge>, OrbitraError> {
        let mut body = String::from("{");
        let mut first = true;
        json_kv(&mut body, &mut first, "wallet", &req.wallet);
        json_kv(&mut body, &mut first, "orgName", &req.org_name);
        json_kv(&mut body, &mut first, "kind", "SEP10");
        body.push('}');
        let resp = self.execute_raw(
            HttpMethod::Post,
            "/api/v1/auth/register/challenge",
            &[],
            None,
            Some(body),
            false,
        )?;
        Ok(Response {
            http_status: resp.status,
            body: json::decode_challenge(&resp.body)?,
        })
    }

    pub fn register_verify(
        &self,
        req: &RegisterVerifyRequest,
    ) -> Result<R3AuthResult, OrbitraError> {
        let mut body = String::from("{");
        let mut first = true;
        json_kv(&mut body, &mut first, "challengeId", &req.challenge_id);
        json_kv(&mut body, &mut first, "signature", &req.signature);
        json_kv(&mut body, &mut first, "orgName", &req.org_name);
        body.push('}');
        let resp = self.execute_raw(
            HttpMethod::Post,
            "/api/v1/auth/register/verify",
            &[],
            None,
            Some(body),
            false,
        )?;
        Ok(R3AuthResult {
            status: resp.status,
            identity: json::decode_identity(&resp.body)?,
            csrf_token: header_ci(&resp.headers, "x-orbitra-csrf"),
        })
    }

    pub fn invite_challenge(
        &self,
        req: &InviteChallengeRequest,
    ) -> Result<Response<Challenge>, OrbitraError> {
        let mut body = String::from("{");
        let mut first = true;
        json_kv(&mut body, &mut first, "orgId", &req.org_id);
        json_kv(&mut body, &mut first, "wallet", &req.wallet);
        json_kv(&mut body, &mut first, "inviteToken", &req.invite_token);
        json_kv(&mut body, &mut first, "kind", "SEP10");
        body.push('}');
        let resp = self.execute_raw(
            HttpMethod::Post,
            "/api/v1/auth/invitations/challenge",
            &[],
            None,
            Some(body),
            false,
        )?;
        Ok(Response {
            http_status: resp.status,
            body: json::decode_challenge(&resp.body)?,
        })
    }

    pub fn invite_accept(&self, req: &InviteAcceptRequest) -> Result<R3AuthResult, OrbitraError> {
        let mut body = String::from("{");
        let mut first = true;
        json_kv(&mut body, &mut first, "challengeId", &req.challenge_id);
        json_kv(&mut body, &mut first, "signature", &req.signature);
        body.push('}');
        let resp = self.execute_raw(
            HttpMethod::Post,
            "/api/v1/auth/invitations/accept",
            &[],
            None,
            Some(body),
            false,
        )?;
        Ok(R3AuthResult {
            status: resp.status,
            identity: json::decode_identity(&resp.body)?,
            csrf_token: header_ci(&resp.headers, "x-orbitra-csrf"),
        })
    }

    pub fn select_organization(
        &self,
        org_id: &str,
        headers: &MutationHeaders,
    ) -> Result<R3AuthResult, OrbitraError> {
        let mut body = String::from("{");
        let mut first = true;
        json_kv(&mut body, &mut first, "orgId", org_id);
        body.push('}');
        let resp = self.execute_raw(
            HttpMethod::Post,
            "/api/v1/auth/select-organization",
            &[],
            Some(headers),
            Some(body),
            false,
        )?;
        Ok(R3AuthResult {
            status: resp.status,
            identity: json::decode_identity(&resp.body)?,
            csrf_token: header_ci(&resp.headers, "x-orbitra-csrf"),
        })
    }

    pub fn list_org_members(&self, org_id: &str) -> Result<Response<Vec<User>>, OrbitraError> {
        let seg = validate_path_segment("orgId", org_id)?;
        let path = format!("/api/v1/organizations/{seg}/members");
        let resp = self.execute_raw(HttpMethod::Get, &path, &[], None, None, false)?;
        let mut m = obj_of(json::parse(&resp.body)?, "MembersResponse")?;
        let items = match m.remove("items") {
            Some(Value::Array(arr)) => arr
                .into_iter()
                .map(decode_user_obj)
                .collect::<Result<Vec<_>, _>>()?,
            _ => return Err(OrbitraError::invalid_request("Missing items array.")),
        };
        Ok(Response {
            http_status: resp.status,
            body: items,
        })
    }

    pub fn list_org_invitations(
        &self,
        org_id: &str,
    ) -> Result<Response<Vec<InvitationSummary>>, OrbitraError> {
        let seg = validate_path_segment("orgId", org_id)?;
        let path = format!("/api/v1/organizations/{seg}/invitations");
        let resp = self.execute_raw(HttpMethod::Get, &path, &[], None, None, false)?;
        let mut m = obj_of(json::parse(&resp.body)?, "InvitationsResponse")?;
        let items = match m.remove("items") {
            Some(Value::Array(arr)) => arr
                .into_iter()
                .map(decode_invitation_obj)
                .collect::<Result<Vec<_>, _>>()?,
            _ => return Err(OrbitraError::invalid_request("Missing items array.")),
        };
        Ok(Response {
            http_status: resp.status,
            body: items,
        })
    }

    pub fn create_org_invitation(
        &self,
        org_id: &str,
        req: &CreateInvitationRequest,
        headers: &MutationHeaders,
    ) -> Result<Response<CreatedInvitation>, OrbitraError> {
        let seg = validate_path_segment("orgId", org_id)?;
        let path = format!("/api/v1/organizations/{seg}/invitations");
        let mut body = String::from("{");
        let mut first = true;
        json_kv(&mut body, &mut first, "wallet", &req.wallet);
        json_kv(&mut body, &mut first, "role", role_to_str(&req.role));
        json_kv(&mut body, &mut first, "expiresAt", &req.expires_at);
        body.push('}');
        let resp = self.execute_raw(
            HttpMethod::Post,
            &path,
            &[],
            Some(headers),
            Some(body),
            false,
        )?;
        let mut m = obj_of(json::parse(&resp.body)?, "CreatedInvitation")?;
        let invitation = decode_invitation_obj(
            m.remove("invitation")
                .ok_or_else(|| OrbitraError::invalid_request("Missing invitation object."))?,
        )?;
        let token = req_str(&mut m, "token")?;
        Ok(Response {
            http_status: resp.status,
            body: CreatedInvitation { invitation, token },
        })
    }

    pub fn revoke_org_invitation(
        &self,
        org_id: &str,
        invitation_id: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<InvitationSummary>, OrbitraError> {
        let org_seg = validate_path_segment("orgId", org_id)?;
        let inv_seg = validate_path_segment("invitationId", invitation_id)?;
        let path = format!("/api/v1/organizations/{org_seg}/invitations/{inv_seg}");
        let resp = self.execute_raw(HttpMethod::Delete, &path, &[], Some(headers), None, false)?;
        Ok(Response {
            http_status: resp.status,
            body: decode_invitation_obj(json::parse(&resp.body)?)?,
        })
    }

    /// Users narrowed to read-only on this treasury; everyone else keeps the organization role.
    pub fn list_treasury_members(
        &self,
        treasury_id: &str,
    ) -> Result<Response<Vec<TreasuryMember>>, OrbitraError> {
        let seg = validate_path_segment("treasuryId", treasury_id)?;
        let path = format!("/api/v1/treasuries/{seg}/members");
        let resp = self.execute_raw(HttpMethod::Get, &path, &[], None, None, false)?;
        let mut m = obj_of(json::parse(&resp.body)?, "TreasuryMembersResponse")?;
        let items = match m.remove("items") {
            Some(Value::Array(arr)) => arr
                .into_iter()
                .map(decode_treasury_member_obj)
                .collect::<Result<Vec<_>, _>>()?,
            _ => return Err(OrbitraError::invalid_request("Missing items array.")),
        };
        Ok(Response {
            http_status: resp.status,
            body: items,
        })
    }

    /// Narrows a user to read-only on this treasury.
    pub fn put_treasury_member(
        &self,
        treasury_id: &str,
        user_id: &str,
        req: &TreasuryMemberInput,
        headers: &MutationHeaders,
    ) -> Result<Response<TreasuryMemberChange>, OrbitraError> {
        let tid = validate_path_segment("treasuryId", treasury_id)?;
        let uid = validate_path_segment("userId", user_id)?;
        let path = format!("/api/v1/treasuries/{tid}/members/{uid}");
        let mut body = String::from("{");
        let role = match req.role {
            TreasuryGrantRole::Auditor => "AUDITOR",
        };
        json_kv(&mut body, &mut true, "role", role);
        body.push('}');
        let resp = self.execute_raw(
            HttpMethod::Put,
            &path,
            &[],
            Some(headers),
            Some(body),
            false,
        )?;
        Ok(Response {
            http_status: resp.status,
            body: decode_treasury_member_change(&resp.body)?,
        })
    }

    /// Removes the narrowing: the user gets the full organization role back. It does not remove access.
    pub fn delete_treasury_member(
        &self,
        treasury_id: &str,
        user_id: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<TreasuryMemberChange>, OrbitraError> {
        let tid = validate_path_segment("treasuryId", treasury_id)?;
        let uid = validate_path_segment("userId", user_id)?;
        let path = format!("/api/v1/treasuries/{tid}/members/{uid}");
        let resp = self.execute_raw(HttpMethod::Delete, &path, &[], Some(headers), None, false)?;
        Ok(Response {
            http_status: resp.status,
            body: decode_treasury_member_change(&resp.body)?,
        })
    }

    pub fn get_preparation(
        &self,
        preparation_id: &str,
    ) -> Result<Response<PreparationDetail>, OrbitraError> {
        let seg = validate_path_segment("preparationId", preparation_id)?;
        let path = format!("/api/v1/preparations/{seg}");
        let resp = self.execute_raw(HttpMethod::Get, &path, &[], None, None, false)?;
        let mut m = obj_of(json::parse(&resp.body)?, "PreparationDetail")?;
        Ok(Response {
            http_status: resp.status,
            body: PreparationDetail {
                id: req_str(&mut m, "id")?,
                org_id: req_str(&mut m, "orgId")?,
                treasury_id: req_str(&mut m, "treasuryId")?,
                subject_id: req_str(&mut m, "subjectId")?,
                phase: str_to_phase(&req_str(&mut m, "phase")?)?,
                network: str_to_network(&req_str(&mut m, "network")?)?,
                signer: req_str(&mut m, "signer")?,
                unsigned: req_str(&mut m, "unsigned")?,
                digest: req_str(&mut m, "digest")?,
                status: req_str(&mut m, "status")?,
                expires_at: req_str(&mut m, "expiresAt")?,
                tx_hash: opt_str(&mut m, "txHash")?,
                closed: req_bool(&mut m, "closed")?,
            },
        })
    }

    /// Broadcasts a signed Soroban XDR envelope via the backend relay.
    /// Preserves HTTP 422 and 502 (SUBMISSION_UNKNOWN) BroadcastResponse payloads.
    pub fn broadcast_preparation(
        &self,
        preparation_id: &str,
        req: &BroadcastRequest,
        headers: &MutationHeaders,
    ) -> Result<Response<BroadcastResponse>, OrbitraError> {
        let seg = validate_path_segment("preparationId", preparation_id)?;
        let path = format!("/api/v1/preparations/{seg}/broadcast");
        let csrf = headers
            .csrf
            .as_deref()
            .or(self.csrf.as_deref())
            .filter(|v| !v.is_empty())
            .ok_or_else(|| {
                OrbitraError::invalid_request("Mutation requires X-Orbitra-CSRF header.")
            })?;
        let idempotency_key = headers
            .idempotency_key
            .clone()
            .filter(|v| !v.is_empty())
            .unwrap_or_else(crate::generate_uuid_v4);
        let mut hdrs = BTreeMap::new();
        hdrs.insert("Accept".to_owned(), "application/json".to_owned());
        hdrs.insert("Content-Type".to_owned(), "application/json".to_owned());
        hdrs.insert("X-Orbitra-CSRF".to_owned(), csrf.to_owned());
        hdrs.insert("Idempotency-Key".to_owned(), idempotency_key);
        let mut body = String::from("{");
        let mut first = true;
        json_kv(&mut body, &mut first, "signedTxXdr", &req.signed_tx_xdr);
        json_kv(
            &mut body,
            &mut first,
            "network",
            network_to_str(&req.network),
        );
        body.push('}');
        let HttpResponse {
            status, body: raw, ..
        } = self.transport.send(HttpRequest {
            method: HttpMethod::Post,
            url: self.base.render_url(&path, &[]),
            headers: hdrs,
            body: Some(body),
        })?;
        if matches!(status, 200..=299 | 422 | 502) {
            if let Ok(decoded) = decode_broadcast_response(&raw) {
                return Ok(Response {
                    http_status: status,
                    body: decoded,
                });
            }
        }
        let parsed_err =
            json::decode_error(&raw).unwrap_or_else(|_| crate::fallback_error_for_status(status));
        Err(OrbitraError::new(status, parsed_err))
    }

    pub fn prepare_funding(
        &self,
        treasury_id: &str,
        req: &PrepareFundingRequest,
        headers: &MutationHeaders,
    ) -> Result<Response<Prepared>, OrbitraError> {
        let seg = validate_path_segment("treasuryId", treasury_id)?;
        let path = format!("/api/v1/treasuries/{seg}/funding/prepare");
        let mut body = String::from("{");
        let mut first = true;
        json_kv(
            &mut body,
            &mut first,
            "network",
            network_to_str(&req.network),
        );
        json_kv(&mut body, &mut first, "asset", &req.asset);
        json_kv(&mut body, &mut first, "amount", &req.amount);
        json_kv(&mut body, &mut first, "signer", &req.signer);
        if let Some(ref until) = req.until {
            json_kv(&mut body, &mut first, "until", until);
        }
        body.push('}');
        let resp = self.execute_raw(
            HttpMethod::Post,
            &path,
            &[],
            Some(headers),
            Some(body),
            false,
        )?;
        Ok(Response {
            http_status: resp.status,
            body: json::decode_prepared(&resp.body)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const ORG: &str = "11111111-1111-4111-8111-111111111111";
    const USER_ID: &str = "22222222-2222-4222-8222-222222222222";
    const PREP: &str = "44444444-4444-4444-8444-444444444444";
    const WALLET: &str = "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF";

    struct FnTransport<F>(F);
    impl<F: Fn(HttpRequest) -> Result<HttpResponse, OrbitraError>> Transport for FnTransport<F> {
        fn send(&self, request: HttpRequest) -> Result<HttpResponse, OrbitraError> {
            (self.0)(request)
        }
    }

    #[test]
    fn r3_client_dispatches_all_12_routes_and_preserves_502_unknown() {
        let count = RefCell::new(0usize);
        let t = FnTransport(|req: HttpRequest| {
            *count.borrow_mut() += 1;
            if req.url.ends_with("/broadcast") {
                assert!(req.headers.contains_key("X-Orbitra-CSRF"));
                assert!(req.headers.contains_key("Idempotency-Key"));
                return Ok(HttpResponse {
                    status: 502,
                    headers: BTreeMap::new(),
                    body: format!(
                        "{{\"preparationId\":\"{PREP}\",\"txHash\":\"0x{}\",\"status\":\"SUBMISSION_UNKNOWN\",\"rpcStatus\":null,\"nextStep\":\"Wait\"}}",
                        "ab".repeat(32)
                    ),
                });
            }
            if req.url.ends_with("/challenge") {
                return Ok(HttpResponse {
                    status: 200,
                    headers: BTreeMap::new(),
                    body: format!("{{\"id\":\"{PREP}\",\"payload\":\"AAAA\",\"expiresAt\":\"2026-12-19T00:02:00Z\"}}"),
                });
            }
            if req.url.ends_with("/register/verify")
                || req.url.ends_with("/invitations/accept")
                || req.url.ends_with("/select-organization")
            {
                let mut h = BTreeMap::new();
                h.insert("X-Orbitra-CSRF".to_owned(), "csrf-rot".to_owned());
                return Ok(HttpResponse {
                    status: 200,
                    headers: h,
                    body: format!(
                        "{{\"user\":{{\"id\":\"{USER_ID}\",\"orgId\":\"{ORG}\",\"wallet\":\"{WALLET}\",\"role\":\"ADMIN\",\"enabled\":true}},\"expiresAt\":\"2026-12-19T01:00:00Z\"}}"
                    ),
                });
            }
            if req.url.ends_with("/members") {
                return Ok(HttpResponse {
                    status: 200,
                    headers: BTreeMap::new(),
                    body: format!(
                        "{{\"items\":[{{\"id\":\"{USER_ID}\",\"orgId\":\"{ORG}\",\"wallet\":\"{WALLET}\",\"role\":\"ADMIN\",\"enabled\":true}}]}}"
                    ),
                });
            }
            if req.url.ends_with("/invitations") && req.method == HttpMethod::Get {
                return Ok(HttpResponse {
                    status: 200,
                    headers: BTreeMap::new(),
                    body: format!(
                        "{{\"items\":[{{\"id\":\"{PREP}\",\"orgId\":\"{ORG}\",\"wallet\":\"{WALLET}\",\"role\":\"OPERATOR\",\"expiresAt\":\"2026-12-20T00:00:00Z\",\"usedAt\":null,\"revokedAt\":null,\"createdAt\":\"2026-12-19T00:00:00Z\"}}]}}"
                    ),
                });
            }
            if req.url.ends_with("/invitations") && req.method == HttpMethod::Post {
                return Ok(HttpResponse {
                    status: 201,
                    headers: BTreeMap::new(),
                    body: format!(
                        "{{\"invitation\":{{\"id\":\"{PREP}\",\"orgId\":\"{ORG}\",\"wallet\":\"{WALLET}\",\"role\":\"OPERATOR\",\"expiresAt\":\"2026-12-20T00:00:00Z\",\"usedAt\":null,\"revokedAt\":null,\"createdAt\":\"2026-12-19T00:00:00Z\"}},\"token\":\"once\"}}"
                    ),
                });
            }
            if req.method == HttpMethod::Delete {
                return Ok(HttpResponse {
                    status: 200,
                    headers: BTreeMap::new(),
                    body: format!(
                        "{{\"id\":\"{PREP}\",\"orgId\":\"{ORG}\",\"wallet\":\"{WALLET}\",\"role\":\"OPERATOR\",\"expiresAt\":\"2026-12-20T00:00:00Z\",\"usedAt\":null,\"revokedAt\":\"2026-12-19T00:05:00Z\",\"createdAt\":\"2026-12-19T00:00:00Z\"}}"
                    ),
                });
            }
            if req.url.ends_with("/funding/prepare") {
                return Ok(HttpResponse {
                    status: 200,
                    headers: BTreeMap::new(),
                    body: format!(
                        "{{\"id\":\"{PREP}\",\"phase\":\"APPROVE\",\"network\":\"stellar:testnet\",\"signer\":\"{WALLET}\",\"unsigned\":\"AAAA\",\"digest\":\"0x{}\",\"expiresAt\":\"2026-12-19T00:10:00Z\"}}",
                        "cd".repeat(32)
                    ),
                });
            }
            Ok(HttpResponse {
                status: 200,
                headers: BTreeMap::new(),
                body: format!(
                    "{{\"id\":\"{PREP}\",\"orgId\":\"{ORG}\",\"treasuryId\":\"{ORG}\",\"subjectId\":\"{ORG}\",\"phase\":\"APPROVE\",\"network\":\"stellar:testnet\",\"signer\":\"{WALLET}\",\"unsigned\":\"AAAA\",\"digest\":\"0x{}\",\"status\":\"PREPARED\",\"expiresAt\":\"2026-12-19T00:10:00Z\",\"txHash\":null,\"closed\":false}}",
                    "cd".repeat(32)
                ),
            })
        });

        let client = Client::new("http://127.0.0.1:8087", t)
            .expect("client")
            .with_csrf("csrf-init");
        let mh = MutationHeaders::default();
        assert!(client
            .register_challenge(&RegisterChallengeRequest {
                wallet: WALLET.into(),
                org_name: "O".into()
            })
            .is_ok());
        assert_eq!(
            client
                .register_verify(&RegisterVerifyRequest {
                    challenge_id: PREP.into(),
                    signature: "AAAA".into(),
                    org_name: "O".into()
                })
                .unwrap()
                .csrf_token
                .as_deref(),
            Some("csrf-rot")
        );
        assert!(client
            .invite_challenge(&InviteChallengeRequest {
                org_id: ORG.into(),
                wallet: WALLET.into(),
                invite_token: "t".into()
            })
            .is_ok());
        assert!(client
            .invite_accept(&InviteAcceptRequest {
                challenge_id: PREP.into(),
                signature: "AAAA".into()
            })
            .is_ok());
        assert!(client.select_organization(ORG, &mh).is_ok());
        assert_eq!(client.list_org_members(ORG).unwrap().body.len(), 1);
        assert_eq!(client.list_org_invitations(ORG).unwrap().body.len(), 1);
        assert_eq!(
            client
                .create_org_invitation(
                    ORG,
                    &CreateInvitationRequest {
                        wallet: WALLET.into(),
                        role: Role::Operator,
                        expires_at: "2026-12-20T00:00:00Z".into()
                    },
                    &mh
                )
                .unwrap()
                .body
                .token,
            "once"
        );
        assert!(client
            .revoke_org_invitation(ORG, PREP, &mh)
            .unwrap()
            .body
            .revoked_at
            .is_some());
        assert_eq!(client.get_preparation(PREP).unwrap().body.id, PREP);
        let bc = client
            .broadcast_preparation(
                PREP,
                &BroadcastRequest {
                    signed_tx_xdr: "AAAA".into(),
                    network: NetworkId::StellarTestnet,
                },
                &mh,
            )
            .unwrap();
        assert_eq!(bc.status(), 502);
        assert_eq!(bc.body.status, "SUBMISSION_UNKNOWN");
        assert_eq!(
            client
                .prepare_funding(
                    ORG,
                    &PrepareFundingRequest {
                        network: NetworkId::StellarTestnet,
                        asset: "USDC".into(),
                        amount: "100".into(),
                        signer: WALLET.into(),
                        until: None
                    },
                    &mh
                )
                .unwrap()
                .body
                .id,
            PREP
        );
        assert_eq!(*count.borrow(), 12);
    }

    #[test]
    fn treasury_member_methods_send_expected_requests_and_map_errors() {
        const CSRF: &str = "0x0000000000000000000000000000000000000000000000000000000000000003";
        let seen = RefCell::new(Vec::new());
        let reply = RefCell::new((200u16, String::new()));
        let client = Client::new(
            "http://127.0.0.1:8087",
            FnTransport(|req: HttpRequest| {
                seen.borrow_mut().push(req);
                let (status, body) = reply.borrow().clone();
                Ok(HttpResponse {
                    status,
                    headers: BTreeMap::new(),
                    body,
                })
            }),
        )
        .expect("client");
        let mh = MutationHeaders {
            csrf: Some(CSRF.into()),
            idempotency_key: Some(PREP.into()),
        };
        let input = TreasuryMemberInput {
            role: TreasuryGrantRole::Auditor,
        };
        let set = |status: u16, body: String| *reply.borrow_mut() = (status, body);

        set(
            200,
            format!("{{\"items\":[{{\"userId\":\"{USER_ID}\",\"role\":\"AUDITOR\"}}]}}"),
        );
        assert_eq!(
            client.list_treasury_members(ORG).unwrap().body[0].user_id,
            USER_ID
        );
        set(
            200,
            format!("{{\"userId\":\"{USER_ID}\",\"role\":\"AUDITOR\"}}"),
        );
        let put = client
            .put_treasury_member(ORG, USER_ID, &input, &mh)
            .unwrap()
            .body;
        assert_eq!(put.role, TreasuryMemberState::Auditor);
        assert_eq!(put.changed, None);
        set(
            200,
            format!("{{\"userId\":\"{USER_ID}\",\"role\":\"NONE\",\"changed\":false}}"),
        );
        let del = client
            .delete_treasury_member(ORG, USER_ID, &mh)
            .unwrap()
            .body;
        assert_eq!(del.role, TreasuryMemberState::None);
        assert_eq!(del.changed, Some(false));

        let base = format!("http://127.0.0.1:8087/api/v1/treasuries/{ORG}/members");
        let member = format!("{base}/{USER_ID}");
        let want = [
            ("GET", &base, None),
            ("PUT", &member, Some("{\"role\":\"AUDITOR\"}")),
            ("DELETE", &member, None),
        ];
        assert_eq!(seen.borrow().len(), want.len());
        for (req, (method, url, body)) in seen.borrow().iter().zip(want) {
            assert_eq!(req.method.as_str(), method);
            assert_eq!(&req.url, url);
            assert_eq!(req.body.as_deref(), body);
            let header = |k: &str| req.headers.get(k).map(String::as_str);
            let mutation = method != "GET";
            assert_eq!(header("X-Orbitra-CSRF"), mutation.then_some(CSRF));
            assert_eq!(header("Idempotency-Key"), mutation.then_some(PREP));
        }

        set(
            403,
            format!("{{\"code\":\"FORBIDDEN\",\"message\":\"m\",\"nextStep\":\"n\",\"retryable\":false,\"traceId\":\"{PREP}\"}}"),
        );
        for err in [
            client.list_treasury_members(ORG).unwrap_err(),
            client
                .put_treasury_member(ORG, USER_ID, &input, &mh)
                .unwrap_err(),
            client
                .delete_treasury_member(ORG, USER_ID, &mh)
                .unwrap_err(),
        ] {
            assert_eq!(err.status, 403);
            assert_eq!(err.error.code, orbitra_rail_common::ErrorCode::Forbidden);
        }
    }
}
