//! Every service method must send the verb and path `spec/openapi.yaml` gives its operationId.

use orbitra_sdk::{Client, HttpRequest, HttpResponse, MutationHeaders, OrbitraError, Transport};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
struct Record(RefCell<Vec<HttpRequest>>);
impl Transport for Record {
    fn send(&self, request: HttpRequest) -> Result<HttpResponse, OrbitraError> {
        self.0.borrow_mut().push(request);
        Ok(HttpResponse {
            status: 200,
            headers: BTreeMap::new(),
            body: "{}".to_owned(),
        })
    }
    fn send_bytes(&self, request: HttpRequest) -> Result<(u16, Vec<u8>), OrbitraError> {
        self.0.borrow_mut().push(request);
        Ok((200, Vec::new()))
    }
}

/// operationId to (VERB, path template), read line by line from the spec.
fn operations() -> BTreeMap<String, (String, String)> {
    let mut out = BTreeMap::new();
    let (mut path, mut verb) = ("", String::new());
    for line in include_str!("../../../spec/openapi.yaml").lines() {
        let key = line.trim().trim_end_matches(':').trim_matches(['\'', '"']);
        if line.starts_with("  /") {
            path = key;
        } else if ["get", "post", "put", "delete", "patch"].contains(&key) {
            verb = key.to_uppercase();
        } else if let Some(id) = line.trim().strip_prefix("operationId:") {
            out.insert(id.trim().to_owned(), (verb.clone(), path.to_owned()));
        }
    }
    out
}

#[test]
fn service_methods_match_the_spec() {
    let record = Record::default();
    let c = Client::new("http://127.0.0.1:8087", &record).expect("client");
    let h = MutationHeaders {
        csrf: Some("0x0000000000000000000000000000000000000000000000000000000000000003".into()),
        idempotency_key: None,
    };
    let ops = operations();
    let mut checked = BTreeSet::new();
    let mut check = |id: &str| {
        let sent = record.0.borrow_mut().pop().expect("request");
        let (verb, template) = &ops[id];
        assert_eq!(&format!("{:?}", sent.method).to_uppercase(), verb, "{id}");
        let path = sent
            .url
            .strip_prefix("http://127.0.0.1:8087")
            .expect("origin");
        let path: Vec<&str> = path.split('?').next().unwrap_or(path).split('/').collect();
        let want: Vec<&str> = template.split('/').collect();
        assert_eq!(path.len(), want.len(), "{id}: {path:?} vs {template}");
        for (got, want) in path.iter().zip(&want) {
            assert!(
                want.starts_with('{') || got == want,
                "{id}: {path:?} vs {template}"
            );
        }
        assert!(checked.insert(id.to_owned()), "{id} checked twice");
    };

    c.get_governance("x").expect("get_governance");
    check("getGovernance");
    c.list_governance_proposals("x", None)
        .expect("list_governance_proposals");
    check("listGovernanceProposals");
    c.get_governance_proposal("x", "x")
        .expect("get_governance_proposal");
    check("getGovernanceProposal");
    c.create_governance_proposal("x", "{}", &h)
        .expect("create_governance_proposal");
    check("createGovernanceProposal");
    c.get_limits("x").expect("get_limits");
    check("getLimits");
    c.preflight_limits("x", "x").expect("preflight_limits");
    check("preflightLimits");
    c.create_limit_proposal("x", "{}", &h)
        .expect("create_limit_proposal");
    check("createLimitProposal");
    c.get_risk("x").expect("get_risk");
    check("getRisk");
    c.set_risk_limits("x", "{}", &h).expect("set_risk_limits");
    check("setRiskLimits");
    c.submit_risk_observation("x", "{}", &h)
        .expect("submit_risk_observation");
    check("submitRiskObservation");
    c.submit_risk_verdict("x", "{}", &h)
        .expect("submit_risk_verdict");
    check("submitRiskVerdict");
    c.reset_risk_breaker("x", "{}", &h)
        .expect("reset_risk_breaker");
    check("resetRiskBreaker");
    c.acknowledge_depeg("x", "{}", &h)
        .expect("acknowledge_depeg");
    check("acknowledgeDepeg");
    c.list_evidence_sources("x", None)
        .expect("list_evidence_sources");
    check("listEvidenceSources");
    c.create_evidence_source("x", "{}", &h)
        .expect("create_evidence_source");
    check("createEvidenceSource");
    c.create_evidence_key("x", "x", "{}", &h)
        .expect("create_evidence_key");
    check("createEvidenceKey");
    c.revoke_evidence_key("x", "x", "x", "{}", &h)
        .expect("revoke_evidence_key");
    check("revokeEvidenceKey");
    c.publish_evidence_rule("x", "{}", &h)
        .expect("publish_evidence_rule");
    check("publishEvidenceRule");
    c.list_evidence("x", None).expect("list_evidence");
    check("listEvidence");
    c.submit_evidence("x", "{}", &h).expect("submit_evidence");
    check("submitEvidence");
    c.attest_evidence("x", "x", "{}", &h)
        .expect("attest_evidence");
    check("attestEvidence");
    c.review_evidence("x", "x", "{}", &h)
        .expect("review_evidence");
    check("reviewEvidence");
    c.consume_evidence_payment("x", "x", "{}", &h)
        .expect("consume_evidence_payment");
    check("consumeEvidencePayment");
    c.disclose_evidence("x", "x", None)
        .expect("disclose_evidence");
    check("discloseEvidence");
    c.download_evidence_document("x", "x")
        .expect("download_evidence_document");
    check("downloadEvidenceDocument");
    c.accept_invoice_evidence("x", "x", "{}", &h)
        .expect("accept_invoice_evidence");
    check("acceptInvoiceEvidence");
    c.list_evidence_grants("x", None)
        .expect("list_evidence_grants");
    check("listEvidenceGrants");
    c.create_evidence_grant("x", "{}", &h)
        .expect("create_evidence_grant");
    check("createEvidenceGrant");
    c.revoke_evidence_grant("x", "x", "{}", &h)
        .expect("revoke_evidence_grant");
    check("revokeEvidenceGrant");
    c.list_evidence_access("x", None)
        .expect("list_evidence_access");
    check("listEvidenceAccess");
    c.create_order("x", "{}", &h).expect("create_order");
    check("createOrder");
    c.get_order("x", "x").expect("get_order");
    check("getOrder");
    c.revise_order("x", "x", "{}", &h).expect("revise_order");
    check("reviseOrder");
    c.decide_order("x", "x", "{}", &h).expect("decide_order");
    check("decideOrder");
    c.link_order_invoice("x", "x", "{}", &h)
        .expect("link_order_invoice");
    check("linkOrderInvoice");
    c.add_order_document("x", "x", "{}", &h)
        .expect("add_order_document");
    check("addOrderDocument");
    c.put_milestones("x", "x", "{}", &h)
        .expect("put_milestones");
    check("putMilestones");
    c.get_milestones("x", "x").expect("get_milestones");
    check("getMilestones");
    c.add_milestone_verdict("x", "x", "x", "{}", &h)
        .expect("add_milestone_verdict");
    check("addMilestoneVerdict");
    c.create_milestone_source("x", "{}", &h)
        .expect("create_milestone_source");
    check("createMilestoneSource");
    c.revoke_milestone_source("x", "x", &h)
        .expect("revoke_milestone_source");
    check("revokeMilestoneSource");
    c.dry_run_invoice_batch("x", "{}", &h)
        .expect("dry_run_invoice_batch");
    check("dryRunInvoiceBatch");
    c.commit_invoice_batch("x", "{}", &h)
        .expect("commit_invoice_batch");
    check("commitInvoiceBatch");
    c.get_allocation_rights("x", "x")
        .expect("get_allocation_rights");
    check("getAllocationRights");
    c.cancel_allocation("x", "x", &h)
        .expect("cancel_allocation");
    check("cancelAllocation");
    c.open_payment_dispute("x", "x", "{}", &h)
        .expect("open_payment_dispute");
    check("openPaymentDispute");
    c.resolve_payment_dispute("x", "x", "{}", &h)
        .expect("resolve_payment_dispute");
    check("resolvePaymentDispute");
    c.create_recurring_schedule("x", "{}", &h)
        .expect("create_recurring_schedule");
    check("createRecurringSchedule");
    c.get_recurring_schedule("x", "x")
        .expect("get_recurring_schedule");
    check("getRecurringSchedule");
    c.run_recurring_schedule("x", "x", &h)
        .expect("run_recurring_schedule");
    check("runRecurringSchedule");
    c.skip_recurring_schedule("x", "x", &h)
        .expect("skip_recurring_schedule");
    check("skipRecurringSchedule");
    c.stop_recurring_schedule("x", "x", &h)
        .expect("stop_recurring_schedule");
    check("stopRecurringSchedule");
    c.create_payroll_run("x", "{}", &h)
        .expect("create_payroll_run");
    check("createPayrollRun");
    c.get_payroll_summary("x", "x")
        .expect("get_payroll_summary");
    check("getPayrollSummary");
    c.export_payroll_run("x", "x").expect("export_payroll_run");
    check("exportPayrollRun");
    c.get_payslip("x", "x", "x").expect("get_payslip");
    check("getPayslip");
    c.grant_payroll_export_right("x", "x", &h)
        .expect("grant_payroll_export_right");
    check("grantPayrollExportRight");
    c.revoke_payroll_export_right("x", "x", &h)
        .expect("revoke_payroll_export_right");
    check("revokePayrollExportRight");
    c.create_erp_connection("x", "{}", &h)
        .expect("create_erp_connection");
    check("createErpConnection");
    c.import_erp_invoice("x", "x", "{}", &h)
        .expect("import_erp_invoice");
    check("importErpInvoice");
    c.record_erp_event("x", "x", "{}", &h)
        .expect("record_erp_event");
    check("recordErpEvent");
    c.get_erp_object("x", "x", "x").expect("get_erp_object");
    check("getErpObject");
    c.create_webhook_endpoint("x", "{}", &h)
        .expect("create_webhook_endpoint");
    check("createWebhookEndpoint");
    c.verify_webhook_endpoint("x", "x", "{}", &h)
        .expect("verify_webhook_endpoint");
    check("verifyWebhookEndpoint");
    c.disable_webhook_endpoint("x", "x", &h)
        .expect("disable_webhook_endpoint");
    check("disableWebhookEndpoint");
    c.list_webhook_deliveries("x", "x")
        .expect("list_webhook_deliveries");
    check("listWebhookDeliveries");
    c.create_department("x", "{}", &h)
        .expect("create_department");
    check("createDepartment");
    c.get_department("x", "x").expect("get_department");
    check("getDepartment");
    c.hold_department_budget("x", "x", "{}", &h)
        .expect("hold_department_budget");
    check("holdDepartmentBudget");
    c.create_mandate("x", "{}", &h).expect("create_mandate");
    check("createMandate");
    c.revoke_mandate("x", "x", &h).expect("revoke_mandate");
    check("revokeMandate");
    c.get_mandate_allowance("x", "x")
        .expect("get_mandate_allowance");
    check("getMandateAllowance");
    c.place_mandate_order("x", "x", "{}", &h)
        .expect("place_mandate_order");
    check("placeMandateOrder");
    c.place_machine_order("x", "x", "{}", &h)
        .expect("place_machine_order");
    check("placeMachineOrder");
    c.run_mandate_defense("x", "x", "{}", &h)
        .expect("run_mandate_defense");
    check("runMandateDefense");
    c.decide_mandate_order("x", "x", "{}", &h)
        .expect("decide_mandate_order");
    check("decideMandateOrder");
    c.release_mandate_order("x", "x", &h)
        .expect("release_mandate_order");
    check("releaseMandateOrder");
    c.list_inbound_receivers("x")
        .expect("list_inbound_receivers");
    check("listInboundReceivers");
    c.register_inbound_receiver("x", "{}", &h)
        .expect("register_inbound_receiver");
    check("registerInboundReceiver");
    c.list_inbound_observations("x")
        .expect("list_inbound_observations");
    check("listInboundObservations");
    c.create_settlement_plan("x", "{}", &h)
        .expect("create_settlement_plan");
    check("createSettlementPlan");
    c.get_settlement_plan("x", "x")
        .expect("get_settlement_plan");
    check("getSettlementPlan");
    c.approve_settlement_plan("x", "x", "{}", &h)
        .expect("approve_settlement_plan");
    check("approveSettlementPlan");
    c.amend_settlement_plan("x", "x", "{}", &h)
        .expect("amend_settlement_plan");
    check("amendSettlementPlan");
    c.self_pay_settlement_plan("x", "x", "{}", &h)
        .expect("self_pay_settlement_plan");
    check("selfPaySettlementPlan");
    c.lock_settlement_dispatch("x", "x", "{}", &h)
        .expect("lock_settlement_dispatch");
    check("lockSettlementDispatch");
    c.resolve_settlement_leg("x", "x", 1, "{}", &h)
        .expect("resolve_settlement_leg");
    check("resolveSettlementLeg");
    c.set_sponsor_allowance("x", "{}", &h)
        .expect("set_sponsor_allowance");
    check("setSponsorAllowance");
    c.set_settlement_adapter("x", "{}", &h)
        .expect("set_settlement_adapter");
    check("setSettlementAdapter");
    c.compare_routes("x").expect("compare_routes");
    check("compareRoutes");
    c.get_provider_stats("x").expect("get_provider_stats");
    check("getProviderStats");
    c.get_qualifications("x").expect("get_qualifications");
    check("getQualifications");
    c.approve_valuation("x", "{}", &h)
        .expect("approve_valuation");
    check("approveValuation");
    c.get_exposure("x").expect("get_exposure");
    check("getExposure");
    c.get_liquidity_stress("x", None)
        .expect("get_liquidity_stress");
    check("getLiquidityStress");
    c.call_agent_tool("x", "x", "{}", &h)
        .expect("call_agent_tool");
    check("callAgentTool");
    c.list_agent_tool_proposals("x")
        .expect("list_agent_tool_proposals");
    check("listAgentToolProposals");
    c.create_funding_mandate("x", "{}", &h)
        .expect("create_funding_mandate");
    check("createFundingMandate");
    c.revoke_funding_mandate("x", "x", &h)
        .expect("revoke_funding_mandate");
    check("revokeFundingMandate");
    c.create_funding_pool("x", "{}", &h)
        .expect("create_funding_pool");
    check("createFundingPool");
    c.evaluate_funding_pool("x", "x", &h)
        .expect("evaluate_funding_pool");
    check("evaluateFundingPool");
    c.propose_replenishment("x", "{}", &h)
        .expect("propose_replenishment");
    check("proposeReplenishment");
    c.create_forecast("x", "{}", &h).expect("create_forecast");
    check("createForecast");
    c.get_forecasts("x", "x", 1).expect("get_forecasts");
    check("getForecasts");

    assert_eq!(checked.len(), 104);
}
