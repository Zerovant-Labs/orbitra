//! Governance, limits, risk, evidence, order and enterprise operations (B01-B03, B07, B08, C04).
//!
//! Bodies are JSON text and replies are parsed `json::Value`: the shapes live in `spec/openapi.yaml`.
//! `download_evidence_document` needs a transport that implements `Transport::send_bytes`.

use crate::json::{self, Value};
use crate::{
    validate_path_segment, Client, HttpMethod, HttpRequest, MutationHeaders, OrbitraError,
    Response, Transport,
};

impl<T: Transport> Client<T> {
    fn service(
        &self,
        method: HttpMethod,
        path: &str,
        query: &[(&str, String)],
        headers: Option<&MutationHeaders>,
        body: Option<&str>,
    ) -> Result<Response<Value>, OrbitraError> {
        if let Some(body) = body {
            json::parse(body)?;
        }
        let resp =
            self.execute_raw(method, path, query, headers, body.map(str::to_owned), false)?;
        Ok(Response {
            http_status: resp.status,
            body: json::parse(&resp.body)?,
        })
    }

    /// `GET /api/v1/treasuries/{treasuryId}/governance`. Observed contract governance. A fact that is not OBSERVED is UNKNOWN; lastObserved is not current.
    pub fn get_governance(&self, treasury_id: &str) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Get,
            &format!("/api/v1/treasuries/{treasury_id}/governance"),
            &[],
            None,
            None,
        )
    }

    /// `GET /api/v1/treasuries/{treasuryId}/governance/proposals`. Newest first, at most 100. Includes limit proposals.
    pub fn list_governance_proposals(
        &self,
        treasury_id: &str,
        before: Option<&str>,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let query: Vec<_> = before
            .map(|v| ("before", v.to_owned()))
            .into_iter()
            .collect();
        self.service(
            HttpMethod::Get,
            &format!("/api/v1/treasuries/{treasury_id}/governance/proposals"),
            &query,
            None,
            None,
        )
    }

    /// `GET /api/v1/treasuries/{treasuryId}/governance/proposals/{proposalId}`
    pub fn get_governance_proposal(
        &self,
        treasury_id: &str,
        proposal_id: &str,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let proposal_id = validate_path_segment("proposalId", proposal_id)?;
        self.service(
            HttpMethod::Get,
            &format!("/api/v1/treasuries/{treasury_id}/governance/proposals/{proposal_id}"),
            &[],
            None,
            None,
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/governance/proposals`. Prepares an unsigned transaction. The server never signs; a stored proposal grants nothing.
    pub fn create_governance_proposal(
        &self,
        treasury_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/governance/proposals"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `GET /api/v1/treasuries/{treasuryId}/limits`
    pub fn get_limits(&self, treasury_id: &str) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Get,
            &format!("/api/v1/treasuries/{treasury_id}/limits"),
            &[],
            None,
            None,
        )
    }

    /// `GET /api/v1/treasuries/{treasuryId}/limits/preflight`. Forecast only; never reports allowed. 409 when the intent is no longer pre-submission.
    pub fn preflight_limits(
        &self,
        treasury_id: &str,
        intent_id: &str,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Get,
            &format!("/api/v1/treasuries/{treasury_id}/limits/preflight"),
            &[("intentId", intent_id.to_owned())],
            None,
            None,
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/limits/proposals`. Prepares an unsigned limits transaction.
    pub fn create_limit_proposal(
        &self,
        treasury_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/limits/proposals"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `GET /api/v1/treasuries/{treasuryId}/risk`
    pub fn get_risk(&self, treasury_id: &str) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Get,
            &format!("/api/v1/treasuries/{treasury_id}/risk"),
            &[],
            None,
            None,
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/risk/limits`. Replaces the complete limit set.
    pub fn set_risk_limits(
        &self,
        treasury_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/risk/limits"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/risk/observations`
    pub fn submit_risk_observation(
        &self,
        treasury_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/risk/observations"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/risk/verdicts`
    pub fn submit_risk_verdict(
        &self,
        treasury_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/risk/verdicts"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/risk/breakers/reset`
    pub fn reset_risk_breaker(
        &self,
        treasury_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/risk/breakers/reset"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/risk/depegs/ack`
    pub fn acknowledge_depeg(
        &self,
        treasury_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/risk/depegs/ack"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `GET /api/v1/treasuries/{treasuryId}/evidence/sources`
    pub fn list_evidence_sources(
        &self,
        treasury_id: &str,
        cursor: Option<&str>,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let query: Vec<_> = cursor
            .map(|v| ("cursor", v.to_owned()))
            .into_iter()
            .collect();
        self.service(
            HttpMethod::Get,
            &format!("/api/v1/treasuries/{treasury_id}/evidence/sources"),
            &query,
            None,
            None,
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/evidence/sources`
    pub fn create_evidence_source(
        &self,
        treasury_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/evidence/sources"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/evidence/sources/{sourceId}/keys`
    pub fn create_evidence_key(
        &self,
        treasury_id: &str,
        source_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let source_id = validate_path_segment("sourceId", source_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/evidence/sources/{source_id}/keys"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/evidence/sources/{sourceId}/keys/{keyId}/revoke`
    pub fn revoke_evidence_key(
        &self,
        treasury_id: &str,
        source_id: &str,
        key_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let source_id = validate_path_segment("sourceId", source_id)?;
        let key_id = validate_path_segment("keyId", key_id)?;
        self.service(HttpMethod::Post, &format!("/api/v1/treasuries/{treasury_id}/evidence/sources/{source_id}/keys/{key_id}/revoke"), &[], Some(headers), Some(body))
    }

    /// `POST /api/v1/treasuries/{treasuryId}/evidence/rules`
    pub fn publish_evidence_rule(
        &self,
        treasury_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/evidence/rules"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `GET /api/v1/treasuries/{treasuryId}/evidence`. Status only, no field names or values.
    pub fn list_evidence(
        &self,
        treasury_id: &str,
        cursor: Option<&str>,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let query: Vec<_> = cursor
            .map(|v| ("cursor", v.to_owned()))
            .into_iter()
            .collect();
        self.service(
            HttpMethod::Get,
            &format!("/api/v1/treasuries/{treasury_id}/evidence"),
            &query,
            None,
            None,
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/evidence`
    pub fn submit_evidence(
        &self,
        treasury_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/evidence"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/evidence/{evidenceId}/attestations`
    pub fn attest_evidence(
        &self,
        treasury_id: &str,
        evidence_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let evidence_id = validate_path_segment("evidenceId", evidence_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/evidence/{evidence_id}/attestations"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/evidence/{evidenceId}/reviews`
    pub fn review_evidence(
        &self,
        treasury_id: &str,
        evidence_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let evidence_id = validate_path_segment("evidenceId", evidence_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/evidence/{evidence_id}/reviews"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/evidence/{evidenceId}/payment`
    pub fn consume_evidence_payment(
        &self,
        treasury_id: &str,
        evidence_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let evidence_id = validate_path_segment("evidenceId", evidence_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/evidence/{evidence_id}/payment"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `GET /api/v1/treasuries/{treasuryId}/evidence/{evidenceId}/disclosure`. fields is a comma-separated list. Auditors and narrowed members need a grant. Every call is logged.
    pub fn disclose_evidence(
        &self,
        treasury_id: &str,
        evidence_id: &str,
        fields: Option<&str>,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let evidence_id = validate_path_segment("evidenceId", evidence_id)?;
        let query: Vec<_> = fields
            .map(|v| ("fields", v.to_owned()))
            .into_iter()
            .collect();
        self.service(
            HttpMethod::Get,
            &format!("/api/v1/treasuries/{treasury_id}/evidence/{evidence_id}/disclosure"),
            &query,
            None,
            None,
        )
    }

    /// `GET /api/v1/treasuries/{treasuryId}/evidence/{evidenceId}/document`. The PDF bytes of the
    /// copy the caller may export. No retry.
    pub fn download_evidence_document(
        &self,
        treasury_id: &str,
        evidence_id: &str,
    ) -> Result<Vec<u8>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let evidence_id = validate_path_segment("evidenceId", evidence_id)?;
        let path = format!("/api/v1/treasuries/{treasury_id}/evidence/{evidence_id}/document");
        let (status, bytes) = self.transport.send_bytes(HttpRequest {
            method: HttpMethod::Get,
            url: self.base.render_url(&path, &[]),
            headers: [("Accept".to_owned(), "application/pdf".to_owned())].into(),
            body: None,
        })?;
        if (200..300).contains(&status) {
            return Ok(bytes);
        }
        let error = json::decode_error(&String::from_utf8_lossy(&bytes))
            .unwrap_or_else(|_| crate::fallback_error_for_status(status));
        Err(OrbitraError::new(status, error))
    }

    /// `POST /api/v1/treasuries/{treasuryId}/invoices/{invoiceId}/evidence-acceptance`
    pub fn accept_invoice_evidence(
        &self,
        treasury_id: &str,
        invoice_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let invoice_id = validate_path_segment("invoiceId", invoice_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/invoices/{invoice_id}/evidence-acceptance"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `GET /api/v1/treasuries/{treasuryId}/evidence/grants`
    pub fn list_evidence_grants(
        &self,
        treasury_id: &str,
        cursor: Option<&str>,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let query: Vec<_> = cursor
            .map(|v| ("cursor", v.to_owned()))
            .into_iter()
            .collect();
        self.service(
            HttpMethod::Get,
            &format!("/api/v1/treasuries/{treasury_id}/evidence/grants"),
            &query,
            None,
            None,
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/evidence/grants`. Replaces the member's earlier grant.
    pub fn create_evidence_grant(
        &self,
        treasury_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/evidence/grants"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/evidence/grants/{grantId}/revoke`
    pub fn revoke_evidence_grant(
        &self,
        treasury_id: &str,
        grant_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let grant_id = validate_path_segment("grantId", grant_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/evidence/grants/{grant_id}/revoke"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `GET /api/v1/treasuries/{treasuryId}/evidence/access-log`
    pub fn list_evidence_access(
        &self,
        treasury_id: &str,
        cursor: Option<&str>,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let query: Vec<_> = cursor
            .map(|v| ("cursor", v.to_owned()))
            .into_iter()
            .collect();
        self.service(
            HttpMethod::Get,
            &format!("/api/v1/treasuries/{treasury_id}/evidence/access-log"),
            &query,
            None,
            None,
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/orders`
    pub fn create_order(
        &self,
        treasury_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/orders"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `GET /api/v1/treasuries/{treasuryId}/orders/{orderId}`
    pub fn get_order(
        &self,
        treasury_id: &str,
        order_id: &str,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let order_id = validate_path_segment("orderId", order_id)?;
        self.service(
            HttpMethod::Get,
            &format!("/api/v1/treasuries/{treasury_id}/orders/{order_id}"),
            &[],
            None,
            None,
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/orders/{orderId}/revisions`
    pub fn revise_order(
        &self,
        treasury_id: &str,
        order_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let order_id = validate_path_segment("orderId", order_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/orders/{order_id}/revisions"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/orders/{orderId}/decision`. signature is by the payee key.
    pub fn decide_order(
        &self,
        treasury_id: &str,
        order_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let order_id = validate_path_segment("orderId", order_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/orders/{order_id}/decision"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/orders/{orderId}/invoice`
    pub fn link_order_invoice(
        &self,
        treasury_id: &str,
        order_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let order_id = validate_path_segment("orderId", order_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/orders/{order_id}/invoice"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/orders/{orderId}/documents`
    pub fn add_order_document(
        &self,
        treasury_id: &str,
        order_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let order_id = validate_path_segment("orderId", order_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/orders/{order_id}/documents"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/invoices/{invoiceId}/milestones`. expectedRevision 0 creates.
    pub fn put_milestones(
        &self,
        treasury_id: &str,
        invoice_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let invoice_id = validate_path_segment("invoiceId", invoice_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/invoices/{invoice_id}/milestones"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `GET /api/v1/treasuries/{treasuryId}/invoices/{invoiceId}/milestones`
    pub fn get_milestones(
        &self,
        treasury_id: &str,
        invoice_id: &str,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let invoice_id = validate_path_segment("invoiceId", invoice_id)?;
        self.service(
            HttpMethod::Get,
            &format!("/api/v1/treasuries/{treasury_id}/invoices/{invoice_id}/milestones"),
            &[],
            None,
            None,
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/invoices/{invoiceId}/milestones/{milestoneId}/verdicts`
    pub fn add_milestone_verdict(
        &self,
        treasury_id: &str,
        invoice_id: &str,
        milestone_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let invoice_id = validate_path_segment("invoiceId", invoice_id)?;
        let milestone_id = validate_path_segment("milestoneId", milestone_id)?;
        self.service(HttpMethod::Post, &format!("/api/v1/treasuries/{treasury_id}/invoices/{invoice_id}/milestones/{milestone_id}/verdicts"), &[], Some(headers), Some(body))
    }

    /// `POST /api/v1/treasuries/{treasuryId}/milestone-sources`
    pub fn create_milestone_source(
        &self,
        treasury_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/milestone-sources"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/milestone-sources/{sourceId}/revoke`
    pub fn revoke_milestone_source(
        &self,
        treasury_id: &str,
        source_id: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let source_id = validate_path_segment("sourceId", source_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/milestone-sources/{source_id}/revoke"),
            &[],
            Some(headers),
            None,
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/invoice-batches/dry-run`
    pub fn dry_run_invoice_batch(
        &self,
        treasury_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/invoice-batches/dry-run"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/invoice-batches`. 200 is a replay of an already imported batch.
    pub fn commit_invoice_batch(
        &self,
        treasury_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/invoice-batches"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `GET /api/v1/treasuries/{treasuryId}/allocations/{allocationId}/rights`
    pub fn get_allocation_rights(
        &self,
        treasury_id: &str,
        allocation_id: &str,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let allocation_id = validate_path_segment("allocationId", allocation_id)?;
        self.service(
            HttpMethod::Get,
            &format!("/api/v1/treasuries/{treasury_id}/allocations/{allocation_id}/rights"),
            &[],
            None,
            None,
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/allocations/{allocationId}/cancel`
    pub fn cancel_allocation(
        &self,
        treasury_id: &str,
        allocation_id: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let allocation_id = validate_path_segment("allocationId", allocation_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/allocations/{allocation_id}/cancel"),
            &[],
            Some(headers),
            None,
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/allocations/{allocationId}/disputes`
    pub fn open_payment_dispute(
        &self,
        treasury_id: &str,
        allocation_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let allocation_id = validate_path_segment("allocationId", allocation_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/allocations/{allocation_id}/disputes"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/disputes/{disputeId}/resolve`. The opener cannot resolve.
    pub fn resolve_payment_dispute(
        &self,
        treasury_id: &str,
        dispute_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let dispute_id = validate_path_segment("disputeId", dispute_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/disputes/{dispute_id}/resolve"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/recurring`
    pub fn create_recurring_schedule(
        &self,
        treasury_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/recurring"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `GET /api/v1/treasuries/{treasuryId}/recurring/{scheduleId}`
    pub fn get_recurring_schedule(
        &self,
        treasury_id: &str,
        schedule_id: &str,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let schedule_id = validate_path_segment("scheduleId", schedule_id)?;
        self.service(
            HttpMethod::Get,
            &format!("/api/v1/treasuries/{treasury_id}/recurring/{schedule_id}"),
            &[],
            None,
            None,
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/recurring/{scheduleId}/run`. The only trigger: there is no scheduler. A proposal is a record, not a payment.
    pub fn run_recurring_schedule(
        &self,
        treasury_id: &str,
        schedule_id: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let schedule_id = validate_path_segment("scheduleId", schedule_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/recurring/{schedule_id}/run"),
            &[],
            Some(headers),
            None,
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/recurring/{scheduleId}/skip`
    pub fn skip_recurring_schedule(
        &self,
        treasury_id: &str,
        schedule_id: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let schedule_id = validate_path_segment("scheduleId", schedule_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/recurring/{schedule_id}/skip"),
            &[],
            Some(headers),
            None,
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/recurring/{scheduleId}/stop`
    pub fn stop_recurring_schedule(
        &self,
        treasury_id: &str,
        schedule_id: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let schedule_id = validate_path_segment("scheduleId", schedule_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/recurring/{schedule_id}/stop"),
            &[],
            Some(headers),
            None,
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/payroll-runs`. 200 is an identical replay.
    pub fn create_payroll_run(
        &self,
        treasury_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/payroll-runs"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `GET /api/v1/treasuries/{treasuryId}/payroll-runs/{runId}/summary`
    pub fn get_payroll_summary(
        &self,
        treasury_id: &str,
        run_id: &str,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let run_id = validate_path_segment("runId", run_id)?;
        self.service(
            HttpMethod::Get,
            &format!("/api/v1/treasuries/{treasury_id}/payroll-runs/{run_id}/summary"),
            &[],
            None,
            None,
        )
    }

    /// `GET /api/v1/treasuries/{treasuryId}/payroll-runs/{runId}/export`. Also needs the export right.
    pub fn export_payroll_run(
        &self,
        treasury_id: &str,
        run_id: &str,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let run_id = validate_path_segment("runId", run_id)?;
        self.service(
            HttpMethod::Get,
            &format!("/api/v1/treasuries/{treasury_id}/payroll-runs/{run_id}/export"),
            &[],
            None,
            None,
        )
    }

    /// `GET /api/v1/treasuries/{treasuryId}/payroll-runs/{runId}/payslips/{employeeId}`. The employee only.
    pub fn get_payslip(
        &self,
        treasury_id: &str,
        run_id: &str,
        employee_id: &str,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let run_id = validate_path_segment("runId", run_id)?;
        let employee_id = validate_path_segment("employeeId", employee_id)?;
        self.service(
            HttpMethod::Get,
            &format!(
                "/api/v1/treasuries/{treasury_id}/payroll-runs/{run_id}/payslips/{employee_id}"
            ),
            &[],
            None,
            None,
        )
    }

    /// `PUT /api/v1/treasuries/{treasuryId}/payroll-rights/{userId}`. An admin cannot grant it to themselves.
    pub fn grant_payroll_export_right(
        &self,
        treasury_id: &str,
        user_id: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let user_id = validate_path_segment("userId", user_id)?;
        self.service(
            HttpMethod::Put,
            &format!("/api/v1/treasuries/{treasury_id}/payroll-rights/{user_id}"),
            &[],
            Some(headers),
            None,
        )
    }

    /// `DELETE /api/v1/treasuries/{treasuryId}/payroll-rights/{userId}`
    pub fn revoke_payroll_export_right(
        &self,
        treasury_id: &str,
        user_id: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let user_id = validate_path_segment("userId", user_id)?;
        self.service(
            HttpMethod::Delete,
            &format!("/api/v1/treasuries/{treasury_id}/payroll-rights/{user_id}"),
            &[],
            Some(headers),
            None,
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/erp-connections`
    pub fn create_erp_connection(
        &self,
        treasury_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/erp-connections"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/erp-connections/{connectionId}/imports`
    pub fn import_erp_invoice(
        &self,
        treasury_id: &str,
        connection_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let connection_id = validate_path_segment("connectionId", connection_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/erp-connections/{connection_id}/imports"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/erp-connections/{connectionId}/events`
    pub fn record_erp_event(
        &self,
        treasury_id: &str,
        connection_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let connection_id = validate_path_segment("connectionId", connection_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/erp-connections/{connection_id}/events"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `GET /api/v1/treasuries/{treasuryId}/erp-connections/{connectionId}/objects/{externalId}`
    pub fn get_erp_object(
        &self,
        treasury_id: &str,
        connection_id: &str,
        external_id: &str,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let connection_id = validate_path_segment("connectionId", connection_id)?;
        let external_id = validate_path_segment("externalId", external_id)?;
        self.service(HttpMethod::Get, &format!("/api/v1/treasuries/{treasury_id}/erp-connections/{connection_id}/objects/{external_id}"), &[], None, None)
    }

    /// `POST /api/v1/treasuries/{treasuryId}/webhook-endpoints`. secret appears in the first reply only.
    pub fn create_webhook_endpoint(
        &self,
        treasury_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/webhook-endpoints"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/webhook-endpoints/{webhookId}/verify`
    pub fn verify_webhook_endpoint(
        &self,
        treasury_id: &str,
        webhook_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let webhook_id = validate_path_segment("webhookId", webhook_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/webhook-endpoints/{webhook_id}/verify"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `DELETE /api/v1/treasuries/{treasuryId}/webhook-endpoints/{webhookId}`
    pub fn disable_webhook_endpoint(
        &self,
        treasury_id: &str,
        webhook_id: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let webhook_id = validate_path_segment("webhookId", webhook_id)?;
        self.service(
            HttpMethod::Delete,
            &format!("/api/v1/treasuries/{treasury_id}/webhook-endpoints/{webhook_id}"),
            &[],
            Some(headers),
            None,
        )
    }

    /// `GET /api/v1/treasuries/{treasuryId}/webhook-endpoints/{webhookId}/deliveries`. `sending` says whether the service sends.
    pub fn list_webhook_deliveries(
        &self,
        treasury_id: &str,
        webhook_id: &str,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let webhook_id = validate_path_segment("webhookId", webhook_id)?;
        self.service(
            HttpMethod::Get,
            &format!("/api/v1/treasuries/{treasury_id}/webhook-endpoints/{webhook_id}/deliveries"),
            &[],
            None,
            None,
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/departments`. A mandate only narrows what an agent may dispatch; nothing here grants spending authority.
    pub fn create_department(
        &self,
        treasury_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/departments"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `GET /api/v1/treasuries/{treasuryId}/departments/{departmentId}`. Lifetime budget pool.
    pub fn get_department(
        &self,
        treasury_id: &str,
        department_id: &str,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let department_id = validate_path_segment("departmentId", department_id)?;
        self.service(
            HttpMethod::Get,
            &format!("/api/v1/treasuries/{treasury_id}/departments/{department_id}"),
            &[],
            None,
            None,
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/departments/{departmentId}/holds`. A human hold on the department budget. reference can be used once.
    pub fn hold_department_budget(
        &self,
        treasury_id: &str,
        department_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let department_id = validate_path_segment("departmentId", department_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/departments/{department_id}/holds"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/mandates`. Issued to an agent user. A mandate only narrows what an agent may dispatch; nothing here grants spending authority.
    pub fn create_mandate(
        &self,
        treasury_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/mandates"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/mandates/{mandateId}/revoke`. Stops new orders and dispatch. Existing holds stay.
    pub fn revoke_mandate(
        &self,
        treasury_id: &str,
        mandate_id: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let mandate_id = validate_path_segment("mandateId", mandate_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/mandates/{mandate_id}/revoke"),
            &[],
            Some(headers),
            Some("{}"),
        )
    }

    /// `GET /api/v1/treasuries/{treasuryId}/mandates/{mandateId}/allowance`. Rolling window view. An agent reads only its own mandate.
    pub fn get_mandate_allowance(
        &self,
        treasury_id: &str,
        mandate_id: &str,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let mandate_id = validate_path_segment("mandateId", mandate_id)?;
        self.service(
            HttpMethod::Get,
            &format!("/api/v1/treasuries/{treasury_id}/mandates/{mandate_id}/allowance"),
            &[],
            None,
            None,
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/mandates/{mandateId}/orders`. Binds one intent to the mandate and holds its total debit.
    pub fn place_mandate_order(
        &self,
        treasury_id: &str,
        mandate_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let mandate_id = validate_path_segment("mandateId", mandate_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/mandates/{mandate_id}/orders"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/mandates/{mandateId}/machine-orders`. Signed epoch and next sequence. 200 returns the order an exact duplicate already created.
    pub fn place_machine_order(
        &self,
        treasury_id: &str,
        mandate_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let mandate_id = validate_path_segment("mandateId", mandate_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/mandates/{mandate_id}/machine-orders"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/mandates/{mandateId}/defense`. Only a preauthorized FREEZE_ROUTE succeeds; every other action is refused.
    pub fn run_mandate_defense(
        &self,
        treasury_id: &str,
        mandate_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let mandate_id = validate_path_segment("mandateId", mandate_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/mandates/{mandate_id}/defense"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/mandate-orders/{orderId}/decision`. Signed decision bound to actor, mandate revision and intent. BLOCK releases the hold.
    pub fn decide_mandate_order(
        &self,
        treasury_id: &str,
        order_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let order_id = validate_path_segment("orderId", order_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/mandate-orders/{order_id}/decision"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/mandate-orders/{orderId}/release`. Refused once dispatch was prepared.
    pub fn release_mandate_order(
        &self,
        treasury_id: &str,
        order_id: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let order_id = validate_path_segment("orderId", order_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/mandate-orders/{order_id}/release"),
            &[],
            Some(headers),
            Some("{}"),
        )
    }

    /// `GET /api/v1/treasuries/{treasuryId}/inbound/receivers`. Newest first, at most 100.
    pub fn list_inbound_receivers(
        &self,
        treasury_id: &str,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Get,
            &format!("/api/v1/treasuries/{treasury_id}/inbound/receivers"),
            &[],
            None,
            None,
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/inbound/receivers`. Grants no spending authority. An exact repeat returns the same id.
    pub fn register_inbound_receiver(
        &self,
        treasury_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/inbound/receivers"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `GET /api/v1/treasuries/{treasuryId}/inbound/observations`. Newest first, at most 100.
    pub fn list_inbound_observations(
        &self,
        treasury_id: &str,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Get,
            &format!("/api/v1/treasuries/{treasury_id}/inbound/observations"),
            &[],
            None,
            None,
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/settlement-plans`. Prepares and signs nothing; a stored plan grants nothing.
    pub fn create_settlement_plan(
        &self,
        treasury_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/settlement-plans"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `GET /api/v1/treasuries/{treasuryId}/settlement-plans/{planId}`. Prepares and signs nothing; a stored plan grants nothing.
    pub fn get_settlement_plan(
        &self,
        treasury_id: &str,
        plan_id: &str,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let plan_id = validate_path_segment("planId", plan_id)?;
        self.service(
            HttpMethod::Get,
            &format!("/api/v1/treasuries/{treasury_id}/settlement-plans/{plan_id}"),
            &[],
            None,
            None,
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/settlement-plans/{planId}/approvals`. A second admin approves the current digest.
    pub fn approve_settlement_plan(
        &self,
        treasury_id: &str,
        plan_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let plan_id = validate_path_segment("planId", plan_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/settlement-plans/{plan_id}/approvals"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/settlement-plans/{planId}/amend`. Before dispatch lock only. asset, network, net and feeCap cannot change. Clears approvals.
    pub fn amend_settlement_plan(
        &self,
        treasury_id: &str,
        plan_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let plan_id = validate_path_segment("planId", plan_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/settlement-plans/{plan_id}/amend"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/settlement-plans/{planId}/self-pay`. Drops sponsorship before dispatch lock. Clears approvals.
    pub fn self_pay_settlement_plan(
        &self,
        treasury_id: &str,
        plan_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let plan_id = validate_path_segment("planId", plan_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/settlement-plans/{plan_id}/self-pay"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/settlement-plans/{planId}/dispatch-lock`. One-way. Needs an approval and a registered adapter.
    pub fn lock_settlement_dispatch(
        &self,
        treasury_id: &str,
        plan_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let plan_id = validate_path_segment("planId", plan_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/settlement-plans/{plan_id}/dispatch-lock"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/settlement-plans/{planId}/legs/{position}/resolution`. Retry or reclaim a rejected leg.
    pub fn resolve_settlement_leg(
        &self,
        treasury_id: &str,
        plan_id: &str,
        position: u32,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let plan_id = validate_path_segment("planId", plan_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/settlement-plans/{plan_id}/legs/{position}/resolution"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `PUT /api/v1/treasuries/{treasuryId}/sponsor-allowance`. Sponsorship ceiling shared by the treasury's plans.
    pub fn set_sponsor_allowance(
        &self,
        treasury_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Put,
            &format!("/api/v1/treasuries/{treasury_id}/sponsor-allowance"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `PUT /api/v1/treasuries/{treasuryId}/settlement-adapters`. Register or unregister an adapter. Unregistering blocks new locks only.
    pub fn set_settlement_adapter(
        &self,
        treasury_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Put,
            &format!("/api/v1/treasuries/{treasury_id}/settlement-adapters"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `GET /api/v1/treasuries/{treasuryId}/routing/comparisons`. Unexpired quotes only. Delivery time is not measured (timeSecs is null). Informational.
    pub fn compare_routes(&self, treasury_id: &str) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Get,
            &format!("/api/v1/treasuries/{treasury_id}/routing/comparisons"),
            &[],
            None,
            None,
        )
    }

    /// `GET /api/v1/treasuries/{treasuryId}/routing/provider-stats`. Counts from the treasury's own intents. Informational.
    pub fn get_provider_stats(&self, treasury_id: &str) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Get,
            &format!("/api/v1/treasuries/{treasury_id}/routing/provider-stats"),
            &[],
            None,
            None,
        )
    }

    /// `GET /api/v1/treasuries/{treasuryId}/qualifications`. Both gates fail closed today.
    pub fn get_qualifications(&self, treasury_id: &str) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Get,
            &format!("/api/v1/treasuries/{treasury_id}/qualifications"),
            &[],
            None,
            None,
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/valuations`. An admin's write is the approval. Append-only; used by reports only.
    pub fn approve_valuation(
        &self,
        treasury_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/valuations"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `GET /api/v1/treasuries/{treasuryId}/exposure`. Report only. 409 when a balance observation is stale.
    pub fn get_exposure(&self, treasury_id: &str) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Get,
            &format!("/api/v1/treasuries/{treasury_id}/exposure"),
            &[],
            None,
            None,
        )
    }

    /// `GET /api/v1/treasuries/{treasuryId}/stress`. gasAsset and gasDue go together. 409 when a balance is stale or the report cannot be computed.
    pub fn get_liquidity_stress(
        &self,
        treasury_id: &str,
        gas: Option<(&str, &str)>,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let query: Vec<_> = gas
            .into_iter()
            .flat_map(|(a, d)| [("gasAsset", a.to_owned()), ("gasDue", d.to_owned())])
            .collect();
        self.service(
            HttpMethod::Get,
            &format!("/api/v1/treasuries/{treasury_id}/stress"),
            &query,
            None,
            None,
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/agent-tools/{tool}`. Exact tool list and argument names. A proposal is a note for a human; it creates no intent, hold or approval.
    pub fn call_agent_tool(
        &self,
        treasury_id: &str,
        tool: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let tool = validate_path_segment("tool", tool)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/agent-tools/{tool}"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `GET /api/v1/treasuries/{treasuryId}/agent-tool-proposals`. Newest 100.
    pub fn list_agent_tool_proposals(
        &self,
        treasury_id: &str,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Get,
            &format!("/api/v1/treasuries/{treasury_id}/agent-tool-proposals"),
            &[],
            None,
            None,
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/funding-mandates`. Records a funding plan input. Moves no money.
    pub fn create_funding_mandate(
        &self,
        treasury_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/funding-mandates"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/funding-mandates/{id}/revoke`. Send no body.
    pub fn revoke_funding_mandate(
        &self,
        treasury_id: &str,
        id: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let id = validate_path_segment("id", id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/funding-mandates/{id}/revoke"),
            &[],
            Some(headers),
            None,
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/funding-pools`. Plans a pool. Moves and authorizes no money.
    pub fn create_funding_pool(
        &self,
        treasury_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/funding-pools"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/funding-pools/{id}/evaluate`. Decides on observed commitments. Send no body.
    pub fn evaluate_funding_pool(
        &self,
        treasury_id: &str,
        id: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        let id = validate_path_segment("id", id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/funding-pools/{id}/evaluate"),
            &[],
            Some(headers),
            None,
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/replenishments`. 201 with a proposal when below the floor, otherwise 200 with proposal null and no `authorizesSpend`.
    pub fn propose_replenishment(
        &self,
        treasury_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/replenishments"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `POST /api/v1/treasuries/{treasuryId}/forecasts`. Advisory. One per asset, horizon and day.
    pub fn create_forecast(
        &self,
        treasury_id: &str,
        body: &str,
        headers: &MutationHeaders,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Post,
            &format!("/api/v1/treasuries/{treasury_id}/forecasts"),
            &[],
            Some(headers),
            Some(body),
        )
    }

    /// `GET /api/v1/treasuries/{treasuryId}/forecasts`. Advisory backtest; predicted is null when the evidence is weak.
    pub fn get_forecasts(
        &self,
        treasury_id: &str,
        asset: &str,
        horizon_days: u32,
    ) -> Result<Response<Value>, OrbitraError> {
        let treasury_id = validate_path_segment("treasuryId", treasury_id)?;
        self.service(
            HttpMethod::Get,
            &format!("/api/v1/treasuries/{treasury_id}/forecasts"),
            &[
                ("asset", asset.to_owned()),
                ("horizonDays", horizon_days.to_string()),
            ],
            None,
            None,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BinaryResponse, HttpResponse};
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    struct FnTransport<F>(F);
    impl<F: Fn(HttpRequest) -> Result<HttpResponse, OrbitraError>> Transport for FnTransport<F> {
        fn send(&self, request: HttpRequest) -> Result<HttpResponse, OrbitraError> {
            (self.0)(request)
        }
    }

    #[test]
    fn service_methods_build_requests_and_reject_bad_bodies() {
        let seen = RefCell::new(Vec::new());
        let client = Client::new(
            "http://127.0.0.1:8087",
            FnTransport(|req: HttpRequest| {
                seen.borrow_mut().push(req);
                Ok(HttpResponse {
                    status: 200,
                    headers: BTreeMap::new(),
                    body: "{\"next\":null}".to_owned(),
                })
            }),
        )
        .expect("client");
        let headers = MutationHeaders {
            csrf: Some("0x0000000000000000000000000000000000000000000000000000000000000003".into()),
            idempotency_key: None,
        };
        client.list_evidence("t1", Some("7")).unwrap();
        client.preflight_limits("t1", "i1").unwrap();
        client
            .set_risk_limits("t1", "{\"limits\":[]}", &headers)
            .unwrap();
        assert!(client.set_risk_limits("t1", "{", &headers).is_err());
        assert!(client.get_order("t1", "a/b").is_err());

        let seen = seen.borrow();
        assert_eq!(seen.len(), 3);
        assert!(seen[0].url.ends_with("/treasuries/t1/evidence?cursor=7"));
        assert!(seen[1].url.ends_with("/limits/preflight?intentId=i1"));
        assert_eq!(seen[2].method, HttpMethod::Post);
        assert!(seen[2].headers.contains_key("Idempotency-Key"));
    }

    #[test]
    fn mandate_and_funding_methods_send_the_body_shapes_the_server_accepts() {
        let seen = RefCell::new(Vec::new());
        let client = Client::new(
            "http://127.0.0.1:8087",
            FnTransport(|req: HttpRequest| {
                seen.borrow_mut().push(req);
                Ok(HttpResponse {
                    status: 200,
                    headers: BTreeMap::new(),
                    body: "{}".to_owned(),
                })
            }),
        )
        .expect("client");
        let headers = MutationHeaders {
            csrf: Some("0x0000000000000000000000000000000000000000000000000000000000000003".into()),
            idempotency_key: None,
        };
        client.revoke_funding_mandate("t1", "m1", &headers).unwrap();
        client.release_mandate_order("t1", "o1", &headers).unwrap();
        client.get_forecasts("t1", "a", 7).unwrap();
        client
            .resolve_settlement_leg("t1", "p1", 0, "{}", &headers)
            .unwrap();

        let seen = seen.borrow();
        assert_eq!(seen[0].body, None);
        assert_eq!(seen[1].body.as_deref(), Some("{}"));
        assert!(seen[2].url.ends_with("/forecasts?asset=a&horizonDays=7"));
        assert!(seen[3]
            .url
            .ends_with("/settlement-plans/p1/legs/0/resolution"));
    }

    struct Bytes(u16);
    impl Transport for Bytes {
        fn send(&self, _: HttpRequest) -> Result<HttpResponse, OrbitraError> {
            unreachable!("binary download must not use the text path")
        }
        fn send_bytes(&self, request: HttpRequest) -> Result<BinaryResponse, OrbitraError> {
            assert!(request.url.ends_with("/treasuries/t1/evidence/e1/document"));
            Ok((self.0, vec![0x25, 0x50, 0xff]))
        }
    }

    #[test]
    fn evidence_download_returns_exact_bytes_or_the_error() {
        let ok = Client::new("http://127.0.0.1:8087", Box::new(Bytes(200))).expect("client");
        assert_eq!(
            ok.download_evidence_document("t1", "e1").unwrap(),
            [0x25, 0x50, 0xff]
        );
        let denied = Client::new("http://127.0.0.1:8087", Bytes(403)).expect("client");
        assert!(denied.download_evidence_document("t1", "e1").is_err());
        let text_only = Client::new(
            "http://127.0.0.1:8087",
            FnTransport(|_| unreachable!("no text request")),
        )
        .expect("client");
        assert!(text_only.download_evidence_document("t1", "e1").is_err());
    }
}
