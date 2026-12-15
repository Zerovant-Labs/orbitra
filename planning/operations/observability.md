# Action thresholds
Metrics prefix orbitra_, labels limited to network, provider, route enum, state and result. UTC log fields level, traceId, service, releaseSha, event, route, durationMs and errorCode only. No bodies, addresses, signatures, session values or raw provider errors. Propagate opaque trace ID via outbox context. Metrics are private. E06 triages and L0 coordinates operator action.

| Metric | Threshold | Response |
|---|---|---|
| submission_unknown_total | any new case | P1 hold intent |
| reconciliation_difference_units | any unexplained nonzero | P0 isolate route |
| event_gap_ledgers | any unrecoverable or growing 60s | P1 halt projections |
| oldest_pending_seconds | 1800 | P1 provider review |
| finality_age_seconds | Stellar 60 or Sepolia 1800 | P1 block stale signing |
| provider_errors_total | 5 of last 10 in 5m | P1 disable quotes |
| policy_denials_total | 20 in 5m per route | P2 review |
| approval_expired_total | 5 per hour | P2 inspect delays |
| service_ready | zero for 60s | P1 withdraw traffic |
| claim_open_seconds | 86400 | P2 notify operator |
| checkpoint_lag_seconds | 60 | P1 catch up |
