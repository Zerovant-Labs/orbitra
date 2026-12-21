use crate::{
    project_status, ActionState, DeliveryState, IntentAggregateState, ReceiptState, ReduceError,
    RECOVERY_TIMEOUT_SECONDS,
};
use orbitra_rail_common::{ClaimState, Status};

/// Single source of the claim timelock rule: unlocked at `funded_at + 86_400`, inclusive (86399 locked, 86400 open).
pub fn timelock_unlocks_at(funded_at: u64) -> Result<u64, ReduceError> {
    funded_at
        .checked_add(RECOVERY_TIMEOUT_SECONDS)
        .ok_or(ReduceError::InvalidInput("timelock timestamp overflow"))
}

pub fn timelock_elapsed(funded_at: u64, now_unix_secs: u64) -> bool {
    matches!(timelock_unlocks_at(funded_at), Ok(at) if now_unix_secs >= at)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryEligibility {
    pub status: Status,
    pub retry_eligible: bool,
    pub reclaim_eligible: bool,
    pub timelock_unlocks_at: Option<u64>,
    pub seconds_remaining: u64,
    pub reason: &'static str,
}

pub fn eligible(
    state: &IntentAggregateState,
    now_unix_secs: u64,
) -> Result<RecoveryEligibility, ReduceError> {
    let status = project_status(state);
    let timelock_unlocks_at = match state.funded_at {
        Some(funded_at) => Some(timelock_unlocks_at(funded_at)?),
        None => None,
    };
    let seconds_remaining = match timelock_unlocks_at {
        Some(unlocks_at) => unlocks_at.saturating_sub(now_unix_secs),
        None => 0,
    };

    if state.reconciliation_required {
        return Ok(RecoveryEligibility {
            status,
            retry_eligible: false,
            reclaim_eligible: false,
            timelock_unlocks_at,
            seconds_remaining,
            reason: "RECONCILIATION_REQUIRED",
        });
    }

    if state.receipt == ReceiptState::Disputed {
        return Ok(RecoveryEligibility {
            status,
            retry_eligible: false,
            reclaim_eligible: false,
            timelock_unlocks_at,
            seconds_remaining,
            reason: "RECEIPT_DISPUTED",
        });
    }

    if state.action == ActionState::Completed || state.recovery == Some(ClaimState::Spent) {
        return Ok(RecoveryEligibility {
            status,
            retry_eligible: false,
            reclaim_eligible: false,
            timelock_unlocks_at,
            seconds_remaining,
            reason: "ACTION_ALREADY_COMPLETED",
        });
    }

    if state.recovery == Some(ClaimState::Reclaimed) {
        return Ok(RecoveryEligibility {
            status,
            retry_eligible: false,
            reclaim_eligible: false,
            timelock_unlocks_at,
            seconds_remaining,
            reason: "CLAIM_ALREADY_RECLAIMED",
        });
    }

    if state.action == ActionState::Abandoned {
        return Ok(RecoveryEligibility {
            status,
            retry_eligible: false,
            reclaim_eligible: false,
            timelock_unlocks_at,
            seconds_remaining,
            reason: "ACTION_ABANDONED",
        });
    }

    if state.receipt != ReceiptState::Received {
        let reason = if matches!(
            state.delivery,
            DeliveryState::Pending | DeliveryState::Delayed
        ) {
            "DELIVERY_PENDING"
        } else {
            "ACTION_NOT_FUNDED"
        };
        return Ok(RecoveryEligibility {
            status,
            retry_eligible: false,
            reclaim_eligible: false,
            timelock_unlocks_at,
            seconds_remaining,
            reason,
        });
    }

    if state.action == ActionState::RetryPending || state.retry_overlay_attempt.is_some() {
        return Ok(RecoveryEligibility {
            status,
            retry_eligible: false,
            reclaim_eligible: false,
            timelock_unlocks_at,
            seconds_remaining,
            reason: "RETRY_IN_FLIGHT",
        });
    }

    let unlocked = state
        .funded_at
        .is_some_and(|funded_at| timelock_elapsed(funded_at, now_unix_secs));

    let action_recoverable = state.action == ActionState::ActionFailed
        || (state.action != ActionState::ActionPending
            && matches!(
                state.recovery,
                Some(ClaimState::Funded | ClaimState::Recoverable)
            ));

    let retry_eligible = !state.spend_suppressed && action_recoverable;
    let reclaim_eligible = unlocked || state.recovery == Some(ClaimState::Recoverable);

    let reason = match (retry_eligible, reclaim_eligible) {
        (true, true) => "RETRY_OR_RECLAIM_ELIGIBLE",
        (false, true) => "RECLAIM_ELIGIBLE",
        (true, false) => {
            if timelock_unlocks_at.is_some() {
                "RETRY_ELIGIBLE_TIMELOCK_PENDING"
            } else {
                "RETRY_ELIGIBLE"
            }
        }
        (false, false) => {
            if state.action == ActionState::ActionPending {
                "ACTION_PENDING"
            } else if state.spend_suppressed {
                "SPEND_SUPPRESSED_TIMELOCK_PENDING"
            } else {
                "RECOVERY_NOT_ELIGIBLE"
            }
        }
    };

    Ok(RecoveryEligibility {
        status,
        retry_eligible,
        reclaim_eligible,
        timelock_unlocks_at,
        seconds_remaining,
        reason,
    })
}

pub fn validate_recovery_request(
    state: &IntentAggregateState,
    want_reclaim: bool,
    now_unix_secs: u64,
) -> Result<(), ReduceError> {
    let elig = eligible(state, now_unix_secs)?;

    if state.reconciliation_required {
        return Err(ReduceError::InvalidInput(
            "reconciliation required before recovery",
        ));
    }

    if state.receipt == ReceiptState::Disputed {
        return Err(ReduceError::InvalidInput(
            "receipt disputed; recovery blocked",
        ));
    }

    if state.action == ActionState::Completed || state.recovery == Some(ClaimState::Spent) {
        return Err(ReduceError::InvalidInput(
            "action already completed; recovery blocked",
        ));
    }

    if state.recovery == Some(ClaimState::Reclaimed) || state.action == ActionState::Abandoned {
        return Err(ReduceError::InvalidInput(
            "claim already reclaimed or abandoned",
        ));
    }

    if state.receipt != ReceiptState::Received {
        return Err(ReduceError::InvalidInput(
            "receipt not received; action not funded",
        ));
    }

    if state.action == ActionState::RetryPending || state.retry_overlay_attempt.is_some() {
        return Err(ReduceError::InvalidInput(
            "retry attempt currently in flight",
        ));
    }

    if want_reclaim {
        if elig.reclaim_eligible {
            return Ok(());
        }
        if state.funded_at.is_none() {
            return Err(ReduceError::InvalidInput("recovery claim not funded"));
        }
        if elig.seconds_remaining > 0 {
            return Err(ReduceError::InvalidInput(
                "recovery timelock has not elapsed",
            ));
        }
        return Err(ReduceError::InvalidInput("reclaim not eligible"));
    }

    if elig.retry_eligible {
        return Ok(());
    }
    if state.spend_suppressed {
        return Err(ReduceError::InvalidInput("retry spend suppressed"));
    }
    Err(ReduceError::InvalidInput(
        "retry not eligible in current action state",
    ))
}

pub fn resolve_competing_recovery_attempt(
    state: &IntentAggregateState,
    attempt_is_reclaim: bool,
) -> Result<(), ReduceError> {
    if state.reconciliation_required {
        return Err(ReduceError::InvalidInput(
            "reconciliation required; competing recovery blocked",
        ));
    }

    if state.receipt != ReceiptState::Received {
        return Err(ReduceError::InvalidInput(
            "receipt not received; recovery attempt invalid",
        ));
    }

    if state.action == ActionState::Completed || state.recovery == Some(ClaimState::Spent) {
        return Err(ReduceError::InvalidInput(
            "conflict: action already completed and claim spent",
        ));
    }

    if state.recovery == Some(ClaimState::Reclaimed) || state.action == ActionState::Abandoned {
        if attempt_is_reclaim {
            return Err(ReduceError::InvalidInput(
                "conflict: claim already reclaimed",
            ));
        }
        return Err(ReduceError::InvalidInput(
            "conflict: retry attempted after claim reclaimed",
        ));
    }

    if attempt_is_reclaim {
        if state.action == ActionState::RetryPending || state.retry_overlay_attempt.is_some() {
            return Err(ReduceError::InvalidInput(
                "conflict: reclaim blocked while retry attempt in flight",
            ));
        }
        return Ok(());
    }

    if state.spend_suppressed {
        return Err(ReduceError::InvalidInput(
            "conflict: retry blocked while spend suppressed",
        ));
    }

    Ok(())
}
