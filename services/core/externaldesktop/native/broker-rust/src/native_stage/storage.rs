//! Safe lifetime erasure by slot keys, never by extending a reference lifetime.
//!
//! A call restores the SAME StageMachine over locally borrowed immutable views,
//! executes its existing methods, then captures all state (also on refusal).
//! Only keys/scalars survive the call. The owning adapter may reclaim a slot
//! only when it is absent from `retained_slots`. No policy is implemented here.
use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Slot {
    Intent(u64),
    Stage(u64),
    Live(u64),
    Batch(u64),
    Registry(u64),
}

pub struct CapturedLive<'a> {
    pub outputs: &'a [Output],
    pub children: &'a [Child],
    pub claims: &'a ClaimRegistry<'a>,
}

/// Every lookup must name an exact immutable owned slot. Reverse lookups must
/// use reference identity, not value equality (empty slices can be ambiguous).
pub trait Views<'a> {
    fn intent(&self, key: u64) -> Option<&'a Intent<'a>>;
    fn intent_key(&self, value: &Intent<'_>) -> Option<u64>;
    fn stage(&self, key: u64) -> Option<&'a Stage<'a>>;
    fn live(&self, key: u64) -> Option<CapturedLive<'a>>;
    fn batch(&self, key: u64) -> Option<&'a Batch<'a>>;
    fn stage_key(&self, value: &Stage<'_>) -> Option<u64>;
    fn live_key(&self, outputs: &[Output], children: &[Child]) -> Option<u64>;
    fn claims_key(&self, value: &ClaimRegistry<'_>) -> Option<Slot>;
    fn registry(&self, key: u64) -> Option<&'a ClaimRegistry<'a>>;
    fn batch_key(&self, value: &Batch<'_>) -> Option<u64>;
}

#[derive(Clone)]
struct SavedValidated {
    stage: u64,
    live: u64,
    staged_at: i64,
    bootstrap_sequence: i64,
    intent_handle: u64,
}

#[derive(Clone)]
struct SavedIntent {
    slot: u64,
    serial: u64,
    at: i64,
    proof: crate::native_presentations::GeometryProof,
}

#[derive(Clone)]
pub struct Checkpoint {
    intent: Option<SavedIntent>,
    high_intent: u64,
    pending: Option<(SavedValidated, Option<u64>)>,
    active: Option<(SavedValidated, u64, bool)>,
    claims: Option<Slot>,
    candidate: Option<(StageKey, u64)>,
    high_claim_key: u64,
    high_root_lifetime: u64,
    high_window_like_lifetime: u64,
    retired_generation: i64,
    high_epoch: i64,
    invalidated_epoch: i64,
    last_batch: i64,
    processed_batch: i64,
    last_retirement: Option<(i64, u64, u64)>,
    observed_geometry: Option<StageKey>,
    observed_snapshot_revision: i64,
    observed_snapshot_generation: i64,
}

impl Default for Checkpoint {
    fn default() -> Self {
        Self {
            intent: None,
            high_intent: 0,
            pending: None,
            active: None,
            claims: None,
            candidate: None,
            high_claim_key: 0,
            high_root_lifetime: 0,
            high_window_like_lifetime: 0,
            retired_generation: 0,
            high_epoch: 0,
            invalidated_epoch: 0,
            last_batch: 0,
            processed_batch: 0,
            last_retirement: None,
            observed_geometry: None,
            observed_snapshot_revision: -1,
            observed_snapshot_generation: 0,
        }
    }
}

impl Checkpoint {
    pub fn capture<'a>(
        machine: &StageMachine<'a>,
        views: &impl Views<'a>,
    ) -> Result<Self, Refusal> {
        let saved = |v: &Validated<'_>| -> Result<SavedValidated, Refusal> {
            Ok(SavedValidated {
                stage: views.stage_key(v.stage).ok_or(Refusal::Invalid)?,
                live: views
                    .live_key(v.outputs, v.children)
                    .ok_or(Refusal::Invalid)?,
                staged_at: v.staged_at,
                bootstrap_sequence: v.bootstrap_sequence,
                intent_handle: v.intent_handle,
            })
        };
        let batch = |b| views.batch_key(b).ok_or(Refusal::Invalid);
        Ok(Self {
            intent: machine.intent.as_ref().map(|i| Ok(SavedIntent {
                slot: views.intent_key(i.value).ok_or(Refusal::Invalid)?,
                serial: i.serial, at: i.at, proof: i.proof,
            })).transpose()?,
            high_intent: machine.high_intent,
            pending: machine
                .pending
                .as_ref()
                .map(|p| Ok((saved(&p.validated)?, p.dropped.map(batch).transpose()?)))
                .transpose()?,
            active: machine
                .active
                .as_ref()
                .map(|a| Ok((saved(&a.validated)?, batch(a.batch)?, a.blocked)))
                .transpose()?,
            claims: machine
                .claims
                .map(|c| views.claims_key(c).ok_or(Refusal::Invalid))
                .transpose()?,
            candidate: machine
                .candidate
                .as_ref()
                .map(|c| Ok((c.key, batch(c.batch)?)))
                .transpose()?,
            high_claim_key: machine.high_claim_key,
            high_root_lifetime: machine.high_root_lifetime,
            high_window_like_lifetime: machine.high_window_like_lifetime,
            retired_generation: machine.retired_generation,
            high_epoch: machine.high_epoch,
            invalidated_epoch: machine.invalidated_epoch,
            last_batch: machine.last_batch,
            processed_batch: machine.processed_batch,
            last_retirement: machine.last_retirement,
            observed_geometry: machine.observed_geometry,
            observed_snapshot_revision: machine.observed_snapshot_revision,
            observed_snapshot_generation: machine.observed_snapshot_generation,
        })
    }

    pub fn restore<'a>(&self, views: &impl Views<'a>) -> Result<StageMachine<'a>, Refusal> {
        let validated = |v: &SavedValidated| -> Result<Validated<'a>, Refusal> {
            let live = views.live(v.live).ok_or(Refusal::Invalid)?;
            Ok(Validated {
                stage: views.stage(v.stage).ok_or(Refusal::Invalid)?,
                outputs: live.outputs,
                children: live.children,
                staged_at: v.staged_at,
                bootstrap_sequence: v.bootstrap_sequence,
                intent_handle: v.intent_handle,
            })
        };
        let batch = |key| views.batch(key).ok_or(Refusal::Invalid);
        Ok(StageMachine {
            intent: self.intent.as_ref().map(|i| Ok(intent::Admitted {
                value: views.intent(i.slot).ok_or(Refusal::Invalid)?,
                serial: i.serial, at: i.at, proof: i.proof,
            })).transpose()?,
            high_intent: self.high_intent,
            pending: self
                .pending
                .as_ref()
                .map(|(v, b)| {
                    Ok(Pending {
                        validated: validated(v)?,
                        dropped: b.map(batch).transpose()?,
                    })
                })
                .transpose()?,
            active: self
                .active
                .as_ref()
                .map(|(v, b, blocked)| {
                    Ok(Active {
                        validated: validated(v)?,
                        batch: batch(*b)?,
                        blocked: *blocked,
                    })
                })
                .transpose()?,
            claims: self
                .claims
                .map(|slot| match slot {
                    Slot::Live(key) => views.live(key).map(|v| v.claims).ok_or(Refusal::Invalid),
                    Slot::Registry(key) => views.registry(key).ok_or(Refusal::Invalid),
                    _ => Err(Refusal::Invalid),
                })
                .transpose()?,
            candidate: self
                .candidate
                .map(|(key, b)| {
                    Ok(Candidate {
                        key,
                        batch: batch(b)?,
                    })
                })
                .transpose()?,
            high_claim_key: self.high_claim_key,
            high_root_lifetime: self.high_root_lifetime,
            high_window_like_lifetime: self.high_window_like_lifetime,
            retired_generation: self.retired_generation,
            high_epoch: self.high_epoch,
            invalidated_epoch: self.invalidated_epoch,
            last_batch: self.last_batch,
            processed_batch: self.processed_batch,
            last_retirement: self.last_retirement,
            observed_geometry: self.observed_geometry,
            observed_snapshot_revision: self.observed_snapshot_revision,
            observed_snapshot_generation: self.observed_snapshot_generation,
        })
    }

    /// Exact retained registry owner, not a Live or authority reconstruction.
    pub fn claims_slot(&self) -> Option<Slot> { self.claims }

    pub fn retained_slots(&self) -> impl Iterator<Item = Slot> + '_ {
        [
            self.intent.as_ref().map(|i| Slot::Intent(i.slot)),
            self.pending.as_ref().map(|(v, _)| Slot::Stage(v.stage)),
            self.pending.as_ref().map(|(v, _)| Slot::Live(v.live)),
            self.pending.as_ref().and_then(|(_, b)| b.map(Slot::Batch)),
            self.active.as_ref().map(|(v, _, _)| Slot::Stage(v.stage)),
            self.active.as_ref().map(|(v, _, _)| Slot::Live(v.live)),
            self.active.as_ref().map(|(_, b, _)| Slot::Batch(*b)),
            self.claims,
            self.candidate.map(|(_, b)| Slot::Batch(b)),
        ]
        .into_iter()
        .flatten()
    }
}
