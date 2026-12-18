CREATE VIEW orb_balance_projection WITH (security_invoker = true) AS
WITH latest_observation AS (
  SELECT DISTINCT ON (bo.org_id, bo.treasury_id, bo.account_id, bo.asset)
    bo.id AS observation_id,
    bo.org_id,
    bo.treasury_id,
    bo.account_id,
    bo.asset,
    bo.height,
    bo.block_hash,
    bo.observed,
    bo.observed_at,
    bo.row_no
  FROM orb_balance_observation AS bo
  ORDER BY bo.org_id, bo.treasury_id, bo.account_id, bo.asset, bo.height DESC, bo.observed_at DESC, bo.row_no DESC
),
held_totals AS (
  SELECT
    r.org_id,
    i.treasury_id,
    q.account_id,
    r.asset,
    COALESCE(SUM(r.gross), 0)::numeric(38,0) AS held
  FROM orb_reservation AS r
  JOIN orb_intent AS i
    ON i.org_id = r.org_id
   AND i.id = r.intent_id
  JOIN orb_quote AS q
    ON q.org_id = i.org_id
   AND q.id = i.quote_id
  WHERE r.state = 'HELD'
  GROUP BY r.org_id, i.treasury_id, q.account_id, r.asset
),
in_flight_totals AS (
  SELECT
    i.org_id,
    i.treasury_id,
    q.account_id,
    q.asset,
    COALESCE(SUM(q.gross), 0)::numeric(38,0) AS in_flight
  FROM orb_intent AS i
  JOIN orb_quote AS q
    ON q.org_id = i.org_id
   AND q.id = i.quote_id
  WHERE i.status IN (
    'PREPARED', 'SUBMISSION_UNKNOWN', 'SUBMITTED', 'FINALIZED',
    'PENDING', 'DELAYED', 'DELIVERED', 'RECEIVED',
    'ACTION_PENDING', 'RETRY_PENDING'
  )
  GROUP BY i.org_id, i.treasury_id, q.account_id, q.asset
),
received_totals AS (
  SELECT
    rc.org_id,
    i.treasury_id,
    q.account_id,
    rc.asset,
    COALESCE(SUM(rc.actual), 0)::numeric(38,0) AS received
  FROM orb_receipt AS rc
  JOIN orb_intent AS i
    ON i.org_id = rc.org_id
   AND i.id = rc.intent_id
  JOIN orb_quote AS q
    ON q.org_id = i.org_id
   AND q.id = i.quote_id
  GROUP BY rc.org_id, i.treasury_id, q.account_id, rc.asset
)
SELECT
  lo.observation_id,
  lo.org_id,
  lo.treasury_id,
  lo.account_id,
  ab.network,
  ab.address,
  ab.enabled AS account_enabled,
  lo.asset,
  lo.height,
  lo.block_hash,
  lo.observed,
  COALESCE(ht.held, 0)::numeric(38,0) AS held,
  GREATEST(lo.observed - COALESCE(ht.held, 0), 0)::numeric(38,0) AS available,
  COALESCE(ft.in_flight, 0)::numeric(38,0) AS in_flight,
  COALESCE(rt.received, 0)::numeric(38,0) AS received,
  lo.observed_at,
  lo.row_no
FROM latest_observation AS lo
JOIN orb_account_binding AS ab
  ON ab.org_id = lo.org_id
 AND ab.id = lo.account_id
LEFT JOIN held_totals AS ht
  ON ht.org_id = lo.org_id
 AND ht.treasury_id = lo.treasury_id
 AND ht.account_id = lo.account_id
 AND ht.asset = lo.asset
LEFT JOIN in_flight_totals AS ft
  ON ft.org_id = lo.org_id
 AND ft.treasury_id = lo.treasury_id
 AND ft.account_id = lo.account_id
 AND ft.asset = lo.asset
LEFT JOIN received_totals AS rt
  ON rt.org_id = lo.org_id
 AND rt.treasury_id = lo.treasury_id
 AND rt.account_id = lo.account_id
 AND rt.asset = lo.asset;

CREATE VIEW orb_intent_timeline_projection WITH (security_invoker = true) AS
SELECT
  t.id AS transition_id,
  t.org_id,
  i.treasury_id,
  i.id AS intent_id,
  i.digest AS intent_digest,
  i.status AS intent_status,
  i.revision AS intent_revision,
  t.machine,
  t.prior,
  t.next,
  t.actor,
  t.type,
  t.revision,
  t.evidence_id,
  t.attempt,
  t.effective_at,
  t.observed_at,
  t.row_no
FROM orb_transition AS t
JOIN orb_intent AS i
  ON i.org_id = t.org_id
 AND i.id = t.subject_id;

CREATE VIEW orb_outbox_queue_projection WITH (security_invoker = true) AS
SELECT
  j.id,
  j.org_id,
  j.topic,
  j.dedup,
  j.subject_id,
  j.due_at,
  j.lease_until,
  j.attempts,
  j.outcome,
  (j.outcome = 'PENDING' AND j.lease_until <= now()) AS ready,
  (j.outcome = 'PENDING' AND j.lease_until > now()) AS leased,
  j.row_no
FROM orb_outbox_job AS j;

GRANT SELECT ON orb_balance_projection TO orbitra_runtime;
GRANT SELECT ON orb_intent_timeline_projection TO orbitra_runtime;
GRANT SELECT ON orb_outbox_queue_projection TO orbitra_runtime;
