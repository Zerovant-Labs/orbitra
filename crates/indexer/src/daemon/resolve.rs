//! Operator resolution of a disputed delivery. A dispute closes the observe job for good, so this
//! proves the dispatch and the destination credit from the chains again and, only if both match the
//! stored intent, records the receipt. It reads the chains and never sends a transaction.

use super::*;

const RESOLVED: &str = "intent.reconcile.resolved";

#[derive(Debug, PartialEq, Eq)]
pub enum Resolution {
    /// The intent left `RECONCILIATION_REQUIRED` for this status.
    Resolved(&'static str),
    AlreadyResolved,
}

/// `actor` must be an enabled ADMIN or OPERATOR wallet of this organization.
async fn require_operator(
    tx: &mut Transaction<'_, Postgres>,
    org_id: &str,
    actor: &str,
) -> Result<(), String> {
    let ok: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM orb_user WHERE org_id = $1::uuid AND wallet = $2 \
         AND enabled AND role IN ('ADMIN','OPERATOR'))",
    )
    .bind(org_id)
    .bind(actor)
    .fetch_one(&mut **tx)
    .await
    .map_err(|e| format!("read operator role failed: {e}"))?;
    if ok {
        Ok(())
    } else {
        Err("actor is not an enabled ADMIN or OPERATOR of this organization".to_owned())
    }
}

/// The disputed intent as a job; `None` = an earlier call already resolved it.
async fn load_disputed(
    pool: &PgPool,
    org_id: &str,
    intent_id: &str,
    actor: &str,
) -> Result<Option<LeasedJob>, String> {
    let mut tx = begin_runtime_tx(pool, org_id).await?;
    require_operator(&mut tx, org_id, actor).await?;
    let row = sqlx::query(
        "SELECT i.id::text AS intent_id, i.treasury_id::text AS treasury_id, i.status AS intent_status,
                i.digest AS digest, t.contract AS contract, q.route AS route, q.gross::text AS gross,
                q.beneficiary AS beneficiary, q.action AS action, q.destination_asset AS destination_asset,
                p.tx_hash AS tx_hash, p.network AS network,
                EXISTS (SELECT 1 FROM orb_receipt r WHERE r.org_id = i.org_id AND r.intent_id = i.id) AS received,
                EXISTS (SELECT 1 FROM orb_audit_event a WHERE a.org_id = i.org_id AND a.trace_id = i.id AND a.kind = $3) AS resolved
         FROM orb_intent i
         JOIN orb_quote q ON q.org_id = i.org_id AND q.id = i.quote_id
         JOIN orb_treasury t ON t.org_id = i.org_id AND t.id = i.treasury_id
         LEFT JOIN LATERAL (
             SELECT tx_hash, network FROM orb_preparation
             WHERE org_id = i.org_id AND subject_id = i.id AND phase = 'DISPATCH'
               AND projection_state = 'APPLIED' AND tx_hash IS NOT NULL
             ORDER BY updated_at DESC
             LIMIT 1
         ) p ON true
         WHERE i.org_id = $1::uuid AND i.id = $2::uuid",
    )
    .bind(org_id)
    .bind(intent_id)
    .bind(RESOLVED)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| format!("read intent failed: {e}"))?
    .ok_or("no such intent in this organization")?;
    let status: String = row.get("intent_status");
    if status != "RECONCILIATION_REQUIRED" {
        return if row.get("resolved") {
            Ok(None)
        } else {
            Err(format!("intent is {status}, not RECONCILIATION_REQUIRED"))
        };
    }
    // A stored receipt means something else is in dispute (reorg, ledger): proof of delivery alone
    // does not settle that.
    if row.get("received") {
        return Err("intent already has a receipt; this is not a delivery dispute".to_owned());
    }
    let lease = JobLease {
        org_id: org_id.to_owned(),
        job_id: String::new(),
        topic: String::new(),
        attempts: 0,
        overdue: false,
    };
    job_from_row(&row, org_id, lease)
        .map(Some)
        .ok_or_else(|| "no applied dispatch transaction on a supported route".to_owned())
}

/// Re-prove the dispatch and the delivery from the chains, then record them. Any `Err` leaves the
/// intent as it was.
pub async fn resolve_intent(
    pool: &PgPool,
    cfg: &DaemonConfig,
    org_id: &str,
    intent_id: &str,
    actor: &str,
) -> Result<Resolution, String> {
    let Some(mut job) = load_disputed(pool, org_id, intent_id, actor).await? else {
        return Ok(Resolution::AlreadyResolved);
    };
    let mut cfg = if matches!(
        job.route,
        RouteId::CctpStellarSepoliaUsdcV1 | RouteId::CctpSepoliaStellarUsdcV1
    ) {
        cfg.for_treasury(&job.contract).await?
    } else {
        cfg.clone()
    };
    // An operator is waiting and nothing retries: the daemon's 5s is too short for `getLedgers`.
    cfg.request_timeout = Duration::from_secs(30);
    // Proved afresh: the source proof stored earlier is not trusted here.
    // shortcut: needs the dispatch inside the Soroban RPC retention window; point the RPC URL at an
    // archive node for an older dispute.
    let http = reqwest::Client::new();
    let proof = prove_dispatch(&http, &cfg, &job)
        .await?
        .ok_or("the source transaction is not the dispatch of this intent")?;
    job.source_tx.height = proof.0.to_string();
    job.source_tx.block_hash.clone_from(&proof.1);
    let burn = expected_burn(&job)?;
    let facts = cfg
        .observe_transaction(Some(pool), &job.route, &job.source_tx, burn)
        .await?;
    apply_resolution(pool, &cfg.vault_evm, &job, &proof, &facts, actor)
        .await
        .map(Resolution::Resolved)
}

/// Record what the rail just proved, in one transaction.
pub(super) async fn apply_resolution(
    pool: &PgPool,
    vault: &[u8; 20],
    job: &LeasedJob,
    proof: &(u64, String),
    facts: &[RailFact],
    actor: &str,
) -> Result<&'static str, String> {
    let (mut message, mut credit) = (None, None);
    for fact in facts {
        match fact {
            RailFact::Source(_) => {}
            RailFact::Message(m, _) => message = Some(m),
            RailFact::Credit(r) if credit_matches_intent(job, vault, r) => credit = Some(r),
            RailFact::Credit(_) => return Err("CREDIT_INTENT_MISMATCH".to_owned()),
            RailFact::Dispute(inc) => return Err(inc.code.clone()),
        }
    }
    let (Some(message), Some(credit), Some(dst)) =
        (message, credit, destination_tx(&job.route, facts))
    else {
        return Err("no proof of delivery yet".to_owned());
    };

    let org_id = job.lease.org_id.as_str();
    let db = |e: sqlx::Error| format!("resolve write failed: {e}");
    let projected = |e: ProjectionError| match e {
        ProjectionError::Quarantine { reason } => reason,
        ProjectionError::Database(e) => e,
    };
    let mut tx = begin_runtime_tx(pool, org_id).await?;
    require_operator(&mut tx, org_id, actor).await?;
    let status = if job.action == "TRANSFER" {
        "COMPLETED"
    } else {
        "RECEIVED"
    };
    // First write: it locks the intent, so of two concurrent calls only one records anything.
    move_intent_tx(&mut tx, job, status, &["RECONCILIATION_REQUIRED"]).await?;
    let source_id = store_chain_tx(&mut tx, &job.source_tx).await?;
    insert_inbox_event(
        &mut tx,
        job,
        &NetworkId::StellarTestnet,
        "soroban-ledger",
        &source_event_key(job),
        &job.source_tx.tx_hash,
        &proof.0.to_string(),
        &proof.1,
    )
    .await?;
    let message_id = store_message(&mut tx, job, &source_id, message)
        .await?
        .ok_or("MESSAGE_INTENT_MISMATCH")?;
    store_credit_tx(&mut tx, job, credit, dst, &message_id).await?;

    // The evidence of the dispute, which its incident carries too.
    let disputes: Vec<String> = sqlx::query_scalar(
        "SELECT evidence_id FROM orb_transition WHERE org_id = $1::uuid AND subject_id = $2::uuid \
         AND machine = 'receipt' AND next = 'DISPUTED'",
    )
    .bind(org_id)
    .bind(&job.intent_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?;
    let delivery: Option<String> = sqlx::query_scalar(
        "SELECT next FROM orb_transition WHERE org_id = $1::uuid AND subject_id = $2::uuid \
         AND machine = 'delivery' ORDER BY revision DESC LIMIT 1",
    )
    .bind(org_id)
    .bind(&job.intent_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?;
    let receipt = if disputes.is_empty() {
        "NONE"
    } else {
        "DISPUTED"
    };
    for (machine, prior, next, kind) in [
        (
            "delivery",
            delivery.as_deref().unwrap_or("NONE"),
            "DELIVERED",
            "orbitra.delivery.delivered.v1",
        ),
        (
            "receipt",
            receipt,
            "RECEIVED",
            "orbitra.receipt.received.v1",
        ),
    ] {
        if prior == next {
            continue;
        }
        let rev = next_transition_revision_tx(&mut tx, org_id, &job.intent_id)
            .await
            .map_err(projected)?;
        insert_transition_tx(
            &mut tx,
            org_id,
            &job.intent_id,
            machine,
            prior,
            next,
            "REVIEW",
            kind,
            rev,
            &dst.tx_hash,
            0,
        )
        .await
        .map_err(projected)?;
    }
    sqlx::query(
        "UPDATE orb_incident SET closed = true, resolved_at = now(), resolved_by = $4, \
         resolution = 'delivery re-proved from chain' \
         WHERE org_id = $1::uuid AND treasury_id = $2::uuid AND evidence_id = ANY($3) AND NOT closed",
    )
    .bind(org_id)
    .bind(&job.treasury_id)
    .bind(&disputes)
    .bind(actor)
    .execute(&mut *tx)
    .await
    .map_err(db)?;
    append_audit_event_tx(
        &mut tx,
        org_id,
        &job.treasury_id,
        &job.intent_id,
        actor,
        RESOLVED,
        &dst.tx_hash,
        &sha256_hex32(&[
            job.source_tx.tx_hash.as_bytes(),
            proof.1.as_bytes(),
            dst.block_hash.as_bytes(),
            credit.actual.as_bytes(),
        ]),
    )
    .await
    .map_err(projected)?;
    tx.commit().await.map_err(db)?;
    Ok(status)
}
