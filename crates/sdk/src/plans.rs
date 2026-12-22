//! Plan / allocation routes (spec operationIds createPlan, bindPlan, reserveAllocation,
//! checkAllocationDispatchable) and the optional per-leg Receipt view.
use crate::{
    json, receipt_legs_complete, validate_path_segment, Ack, BindPlanInput, Client,
    CreatePlanInput, HttpMethod, Id, MutationHeaders, OrbitraError, Plan, Receipt, ReceiptLeg,
    Response, RevisionAck, Transport,
};

/// Receipt with the optional `legs` array. `legs: None` is a v1 payload.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReceiptWithLegs {
    pub receipt: Receipt,
    pub legs: Option<Vec<ReceiptLeg>>,
}

impl ReceiptWithLegs {
    /// Same rule as `orbitra_rail_common::receipt_legs_complete`; absent legs are never complete.
    pub fn legs_complete(&self) -> bool {
        self.legs.as_deref().is_some_and(receipt_legs_complete)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ReceiptWithLegsOutcome {
    Pending(Ack),
    Finalized(Box<ReceiptWithLegs>),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AllocationState {
    Held,
    Accepted,
    Released,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Allocation {
    pub id: Id,
    pub invoice_id: Id,
    pub payee_id: Id,
    pub leg_id: String,
    pub fact_id: String,
    pub amount: String,
    pub state: AllocationState,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReserveAllocationInput {
    pub payee_id: Id,
    pub leg_id: String,
    pub fact_id: String,
    pub amount: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CreatePlanRequest {
    pub treasury_id: Id,
    pub invoice_id: Id,
    pub headers: MutationHeaders,
    pub body: CreatePlanInput,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BindPlanRequest {
    pub treasury_id: Id,
    pub plan_id: Id,
    pub headers: MutationHeaders,
    pub body: BindPlanInput,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReserveAllocationRequest {
    pub treasury_id: Id,
    pub invoice_id: Id,
    pub headers: MutationHeaders,
    pub body: ReserveAllocationInput,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CheckAllocationDispatchableRequest {
    pub treasury_id: Id,
    pub allocation_id: Id,
    pub headers: MutationHeaders,
}

impl<T: Transport> Client<T> {
    pub fn create_plan(&self, req: CreatePlanRequest) -> Result<Response<Plan>, OrbitraError> {
        let tid = validate_path_segment("treasuryId", &req.treasury_id)?;
        let iid = validate_path_segment("invoiceId", &req.invoice_id)?;
        let path = format!("/api/v1/treasuries/{tid}/invoices/{iid}/plans");
        let raw = json::encode_create_plan(&req.body)?;
        let res = self.execute_raw(
            HttpMethod::Post,
            &path,
            &[],
            Some(&req.headers),
            Some(raw),
            false,
        )?;
        Ok(Response {
            http_status: res.status,
            body: json::decode_plan(&res.body)?,
        })
    }

    pub fn bind_plan(&self, req: BindPlanRequest) -> Result<Response<RevisionAck>, OrbitraError> {
        let tid = validate_path_segment("treasuryId", &req.treasury_id)?;
        let pid = validate_path_segment("planId", &req.plan_id)?;
        let path = format!("/api/v1/treasuries/{tid}/plans/{pid}/intents");
        let raw = json::encode_bind_plan(&req.body);
        let res = self.execute_raw(
            HttpMethod::Post,
            &path,
            &[],
            Some(&req.headers),
            Some(raw),
            false,
        )?;
        Ok(Response {
            http_status: res.status,
            body: json::decode_revision_ack(&res.body)?,
        })
    }

    pub fn reserve_allocation(
        &self,
        req: ReserveAllocationRequest,
    ) -> Result<Response<Allocation>, OrbitraError> {
        let tid = validate_path_segment("treasuryId", &req.treasury_id)?;
        let iid = validate_path_segment("invoiceId", &req.invoice_id)?;
        let path = format!("/api/v1/treasuries/{tid}/invoices/{iid}/allocations");
        let raw = json::encode_reserve_allocation(&req.body);
        let res = self.execute_raw(
            HttpMethod::Post,
            &path,
            &[],
            Some(&req.headers),
            Some(raw),
            false,
        )?;
        Ok(Response {
            http_status: res.status,
            body: json::decode_allocation(&res.body)?,
        })
    }

    pub fn check_allocation_dispatchable(
        &self,
        req: CheckAllocationDispatchableRequest,
    ) -> Result<Response<Ack>, OrbitraError> {
        let tid = validate_path_segment("treasuryId", &req.treasury_id)?;
        let aid = validate_path_segment("allocationId", &req.allocation_id)?;
        let path = format!("/api/v1/treasuries/{tid}/allocations/{aid}/dispatch-check");
        let res = self.execute_raw(
            HttpMethod::Post,
            &path,
            &[],
            Some(&req.headers),
            None,
            false,
        )?;
        Ok(Response {
            http_status: res.status,
            body: json::decode_ack(&res.body)?,
        })
    }

    /// Like `receipt`, keeping the optional per-leg view (`legs`).
    pub fn receipt_with_legs(
        &self,
        intent_id: &str,
    ) -> Result<Response<ReceiptWithLegsOutcome>, OrbitraError> {
        let iid = validate_path_segment("intentId", intent_id)?;
        let path = format!("/api/v1/intents/{iid}/receipt");
        let res = self.execute_raw(HttpMethod::Get, &path, &[], None, None, false)?;
        let body = if res.status == 202 {
            ReceiptWithLegsOutcome::Pending(json::decode_ack(&res.body)?)
        } else {
            ReceiptWithLegsOutcome::Finalized(Box::new(json::decode_receipt_with_legs(&res.body)?))
        };
        Ok(Response {
            http_status: res.status,
            body,
        })
    }
}
