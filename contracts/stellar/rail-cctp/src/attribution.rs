//! Inbound CCTP attribution predicate (SET-01). Pure, no storage: the caller persists `used`.
//! shortcut: this is the matching rule only; the atomic on-chain credit binding to the official
//! forwarder is unproven (system.md "Inbound attribution experiment"), so governed inbound stays held.

/// One pre-registered receiver per approved plan.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Registration {
    pub receiver: [u8; 32],
    pub plan_digest: [u8; 32],
    pub forwarder: [u8; 32],
    pub source_domain: u32,
    pub nonce: [u8; 32],
    pub asset: [u8; 32],
    pub min_net: i128,
    pub max_net: i128,
    pub used: bool,
}

/// Chain-derived facts for one forwarder mint. Never relayer claims.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Observation {
    pub finalized: bool,
    pub source_domain: u32,
    pub nonce: [u8; 32],
    pub forwarder: [u8; 32],
    pub hook_receiver: [u8; 32],
    pub hook_plan_digest: [u8; 32],
    pub asset: [u8; 32],
    /// Net minted by the forwarder.
    pub minted: i128,
    /// Measured token delta on the registered receiver.
    pub receiver_delta: i128,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum QuarantineReason {
    NotFinal,
    Unsolicited,
    Ambiguous,
    Mismatch,
    Amount,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Decision {
    /// Credit `net` to registration `index`; caller must mark it used atomically.
    Credit {
        index: usize,
        net: i128,
    },
    /// Nonce already consumed: credits zero.
    Replay,
    Quarantine(QuarantineReason),
}

pub fn attribute(regs: &[Registration], obs: &Observation) -> Decision {
    if !obs.finalized {
        return Decision::Quarantine(QuarantineReason::NotFinal);
    }
    let mut hit = None;
    let mut count = 0usize;
    for (i, r) in regs.iter().enumerate() {
        if r.nonce == obs.nonce && r.source_domain == obs.source_domain {
            count += 1;
            hit = Some(i);
        }
    }
    let i = match (count, hit) {
        (0, _) => return Decision::Quarantine(QuarantineReason::Unsolicited),
        (1, Some(i)) => i,
        _ => return Decision::Quarantine(QuarantineReason::Ambiguous),
    };
    let r = &regs[i];
    if r.used {
        return Decision::Replay;
    }
    if r.forwarder != obs.forwarder
        || r.receiver != obs.hook_receiver
        || r.plan_digest != obs.hook_plan_digest
        || r.asset != obs.asset
    {
        return Decision::Quarantine(QuarantineReason::Mismatch);
    }
    if obs.minted != obs.receiver_delta || obs.minted < r.min_net || obs.minted > r.max_net {
        return Decision::Quarantine(QuarantineReason::Amount);
    }
    Decision::Credit {
        index: i,
        net: obs.minted,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reg(n: u8, recv: u8) -> Registration {
        Registration {
            receiver: [recv; 32],
            plan_digest: [0xaa; 32],
            forwarder: [0xf0; 32],
            source_domain: 0,
            nonce: [n; 32],
            asset: [0xc0; 32],
            min_net: 90,
            max_net: 100,
            used: false,
        }
    }

    fn obs(n: u8, recv: u8) -> Observation {
        Observation {
            finalized: true,
            source_domain: 0,
            nonce: [n; 32],
            forwarder: [0xf0; 32],
            hook_receiver: [recv; 32],
            hook_plan_digest: [0xaa; 32],
            asset: [0xc0; 32],
            minted: 95,
            receiver_delta: 95,
        }
    }

    #[test]
    fn single_match_credits_exact_net() {
        let regs = [reg(1, 1), reg(2, 2)];
        assert_eq!(
            attribute(&regs, &obs(2, 2)),
            Decision::Credit { index: 1, net: 95 }
        );
    }

    #[test]
    fn replay_credits_zero() {
        let mut regs = [reg(1, 1)];
        regs[0].used = true;
        assert_eq!(attribute(&regs, &obs(1, 1)), Decision::Replay);
    }

    #[test]
    fn unsolicited_and_two_matches_quarantine() {
        assert_eq!(
            attribute(&[reg(1, 1)], &obs(9, 1)),
            Decision::Quarantine(QuarantineReason::Unsolicited)
        );
        assert_eq!(
            attribute(&[reg(1, 1), reg(1, 2)], &obs(1, 1)),
            Decision::Quarantine(QuarantineReason::Ambiguous)
        );
    }

    #[test]
    fn mismatches_quarantine() {
        let regs = [reg(1, 1)];
        let mut o = obs(1, 2); // wrong receiver in hook
        assert_eq!(
            attribute(&regs, &o),
            Decision::Quarantine(QuarantineReason::Mismatch)
        );
        o = obs(1, 1);
        o.forwarder = [0xee; 32];
        assert_eq!(
            attribute(&regs, &o),
            Decision::Quarantine(QuarantineReason::Mismatch)
        );
        o = obs(1, 1);
        o.asset = [0xee; 32];
        assert_eq!(
            attribute(&regs, &o),
            Decision::Quarantine(QuarantineReason::Mismatch)
        );
        o = obs(1, 1);
        o.hook_plan_digest = [0xee; 32];
        assert_eq!(
            attribute(&regs, &o),
            Decision::Quarantine(QuarantineReason::Mismatch)
        );
    }

    #[test]
    fn nonfinal_and_amount_quarantine() {
        let regs = [reg(1, 1)];
        let mut o = obs(1, 1);
        o.finalized = false;
        assert_eq!(
            attribute(&regs, &o),
            Decision::Quarantine(QuarantineReason::NotFinal)
        );
        o = obs(1, 1);
        o.receiver_delta = 94; // short credit
        assert_eq!(
            attribute(&regs, &o),
            Decision::Quarantine(QuarantineReason::Amount)
        );
        o = obs(1, 1);
        o.minted = 101;
        o.receiver_delta = 101;
        assert_eq!(
            attribute(&regs, &o),
            Decision::Quarantine(QuarantineReason::Amount)
        );
    }
}
