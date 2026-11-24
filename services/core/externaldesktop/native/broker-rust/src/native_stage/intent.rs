//! Paired pre-apply intent / post-apply input epoch in the SAME StageMachine.
//! No Task transaction, native claim issuer, ARM/enable, or client ACK here.
use super::*;
use crate::native_presentations::GeometryProof;

/// Trusted independently sampled broker/WMS values BEFORE Task mutation.
/// `current` and Frame.base_revision are retained unchanged for this intent.
/// No children/claims/native SF completion need exist at admission time.
pub struct Intent<'a> {
    pub atlas_revision: i64,
    pub lease: Lease,
    pub expires_at: i64,
    pub caller: Caller<'a>,
    pub current: &'a Snapshot<'a>,
    pub desired: &'a Frame<'a>,
    pub origins: &'a [ViewportOrigin],
    pub seams: &'a [Seam],
    pub outputs: &'a [Output],
}

/// Fresh call-only authority environment; never retained or manufactured Live.
pub struct IntentObservation<'a> {
    pub caller: Caller<'a>,
    pub environment: Environment<'a>,
    /// Independently resolved NOW, not the proposed retained intent.outputs.
    pub outputs: &'a [Output],
    pub now: i64,
}

pub(super) struct Admitted<'a> {
    pub(super) value: &'a Intent<'a>,
    pub(super) serial: u64,
    pub(super) at: i64,
    pub(super) proof: GeometryProof,
}

fn caller_same(a: &Caller<'_>, b: &Caller<'_>) -> bool {
    a.uid == b.uid
        && a.user_id == b.user_id
        && a.package_name == b.package_name
        && a.signer_sha256 == b.signer_sha256
        && a.shared_uid == b.shared_uid
}

impl Admitted<'_> {
    pub(super) fn plan(&self) -> GeometryPlan<'_> {
        GeometryPlan::reborrow(
            self.proof,
            self.value.current,
            self.value.desired,
            self.value.origins,
        )
    }

    pub(super) fn authority_live(
        &self,
        authority: &dyn AuthorityView,
        caller: &Caller<'_>,
        environment: &Environment<'_>,
        outputs: &[Output],
        now: i64,
    ) -> bool {
        caller_same(&self.value.caller, caller)
            && now >= self.at
            && now < self.value.expires_at
            && authorized_parts(
                authority,
                caller,
                environment,
                outputs,
                now,
                self.value.lease,
            )
            && outputs.len() == self.value.outputs.len()
            && self
                .value
                .outputs
                .iter()
                .all(|old| output(outputs, old.endpoint()).is_some())
    }

    pub(super) fn validate_epoch(&self, stage: &Stage<'_>, live: &Live<'_>) -> Result<(), Refusal> {
        let original = self.value;
        if stage.lease != original.lease
            || stage.expires_at != original.expires_at
            || stage.key.atlas_revision != original.atlas_revision
            || stage.key.geometry_revision != live.snapshot.revision
            || !snapshot_same(stage.current, original.current)
            || !frame_same(stage.desired, original.desired)
            || stage.origins != original.origins
            || stage.seams != original.seams
            || live.outputs.len() != original.outputs.len()
            || !live.outputs.iter().all(|now| {
                original
                    .outputs
                    .iter()
                    .any(|old| now.display == old.display && now.incarnation == old.incarnation)
            })
            || live.snapshot.topology.displays != original.current.topology.displays
            || !native_frame::placements_match(live.snapshot, original.desired)
            || live.snapshot.tasks.len() != original.current.tasks.len()
            || !original.current.tasks.iter().all(|old| {
                live.snapshot.tasks.iter().any(|now| {
                    old.token == now.token
                        && old.minimum_width == now.minimum_width
                        && old.minimum_height == now.minimum_height
                        && old.resizable == now.resizable
                })
            })
        {
            return Err(Refusal::GeometryChanged);
        }
        Ok(())
    }
}

impl<'a> StageMachine<'a> {
    /// Only this owner issues a usable intent handle. A value constructor alone
    /// cannot seal an epoch. Invalid proposals do not change successful readback.
    pub fn admit_intent(
        &mut self,
        intent: &'a Intent<'a>,
        authority: &dyn AuthorityView,
        observation: &IntentObservation<'_>,
    ) -> Result<u64, Refusal> {
        if let Some(old) = &self.intent {
            if !old.authority_live(
                authority,
                &observation.caller,
                &observation.environment,
                observation.outputs,
                observation.now,
            ) {
                let generation = old.value.lease.generation;
                self.revoke(generation);
                return Err(Refusal::Revoked);
            }
        }
        // Also retire an old legacy stage on genuine fresh authority loss.
        if let Some(old) = self
            .pending
            .as_ref()
            .map(|p| &p.validated)
            .or_else(|| self.active.as_ref().map(|a| &a.validated))
        {
            if !authorized_parts(
                authority,
                &observation.caller,
                &observation.environment,
                observation.outputs,
                observation.now,
                old.stage.lease,
            ) {
                let generation = old.stage.key.authority_generation;
                self.revoke(generation);
                return Err(Refusal::Revoked);
            }
        }
        if !authorized_parts(
            authority,
            &observation.caller,
            &observation.environment,
            observation.outputs,
            observation.now,
            intent.lease,
        ) || !caller_same(&intent.caller, &observation.caller)
            || intent.expires_at <= observation.now
            || intent.lease.generation <= self.retired_generation
        {
            return Err(Refusal::Revoked);
        }
        // A malformed proposal must not revoke a still-valid existing scope.
        // Loss checks above use ONLY the independent current observation.
        if intent.outputs != observation.outputs {
            return Err(Refusal::Invalid);
        }
        if intent.atlas_revision < 0
            || intent.current.generation != intent.lease.generation
            || intent.current.topology.revision != observation.environment.topology.revision
            || intent.current.topology.displays != observation.environment.topology.displays
            || intent.current.generation < self.observed_snapshot_generation
            || (intent.current.generation == self.observed_snapshot_generation
                && intent.current.revision < self.observed_snapshot_revision)
            || self
                .intent
                .as_ref()
                .is_some_and(|old| intent.atlas_revision <= old.value.atlas_revision)
        {
            return Err(Refusal::Stale);
        }
        let plan = GeometryPlan::validate(intent.current, intent.desired, intent.origins)
            .map_err(|_| Refusal::Invalid)?;
        if intent.seams.len() > MAX_PRESENTATIONS {
            return Err(Refusal::Overflow);
        }
        // Reuse the SAME seam predicate, without constructing a placeholder Stage.
        for (i, seam) in intent.seams.iter().enumerate() {
            if !seam_valid(*seam, intent.origins, intent.outputs)
                || intent.seams[..i].iter().any(|old| {
                    old.source == seam.source
                        && old.edge == seam.edge
                        && old.start < seam.end
                        && seam.start < old.end
                })
            {
                return Err(Refusal::Invalid);
            }
        }
        let serial = self.high_intent.checked_add(1).ok_or(Refusal::Overflow)?;
        self.intent = Some(Admitted {
            value: intent,
            serial,
            at: observation.now,
            proof: plan.proof(),
        });
        self.high_intent = serial;
        self.observed_snapshot_generation = intent.current.generation;
        self.observed_snapshot_revision = intent.current.revision;
        // Accepted replacement only: preserve old active readback but block it.
        self.pending = None;
        self.candidate = None;
        if let Some(active) = &mut self.active {
            active.blocked = true;
        }
        Ok(serial)
    }

    pub fn intent_handle(&self) -> Option<u64> {
        self.intent.as_ref().map(|i| i.serial)
    }

    /// Explicitly renew the SAME geometry intent under fresh authority, before
    /// its current deadline. This neither renews the broker lease nor enables
    /// input. Native must re-PARK, obtain a fresh B0 and seal a higher epoch.
    /// The independent authority must cover the entire proposed time interval.
    pub fn renew_intent(
        &mut self,
        handle: u64,
        replacement: &'a Intent<'a>,
        authority: &dyn AuthorityView,
        observation: &IntentObservation<'_>,
    ) -> Result<(), Refusal> {
        let admitted = self.intent.as_ref().ok_or(Refusal::Stale)?;
        if admitted.serial != handle {
            return Err(Refusal::Stale);
        }
        if !admitted.authority_live(authority, &observation.caller,
                &observation.environment, observation.outputs, observation.now) {
            let generation = admitted.value.lease.generation;
            self.revoke(generation);
            return Err(Refusal::Revoked);
        }
        let original = admitted.value;
        if replacement.expires_at <= original.expires_at {
            return Err(Refusal::Stale);
        }
        // A changed geometry/identity is a new intent, not a renewal. Retain
        // the original pre-apply snapshot and Frame.base_revision verbatim.
        if replacement.lease != original.lease
            || !caller_same(&replacement.caller, &original.caller)
            || replacement.atlas_revision != original.atlas_revision
            || !snapshot_same(replacement.current, original.current)
            || !frame_same(replacement.desired, original.desired)
            || replacement.origins != original.origins
            || replacement.seams != original.seams
            || replacement.outputs != original.outputs
            || replacement.outputs != observation.outputs
        {
            return Err(Refusal::Invalid);
        }
        // Coverage is not a future clock observation. The WMS lender must keep
        // rejecting owns(future) and instead prove this exclusive bound from
        // its existing exact UI leases while checking the actual current time.
        if !authority.covers_until(&observation.caller, original.lease.generation,
                observation.now, replacement.expires_at) {
            return Err(Refusal::Invalid);
        }
        let admitted = self.intent.as_mut().ok_or(Refusal::Stale)?;
        admitted.value = replacement;
        admitted.at = observation.now;
        self.pending = None;
        self.candidate = None;
        self.invalidated_epoch = self.invalidated_epoch.max(self.high_epoch);
        if let Some(active) = &mut self.active {
            active.blocked = true;
        }
        Ok(())
    }

    /// Read the SAME admitted geometry proof under a fresh trusted lender.
    /// This issues no input key, claim, transition, or application receipt.
    pub fn intent_plan(&mut self, handle: u64, authority: &dyn AuthorityView,
            observation: &IntentObservation<'_>) -> Result<GeometryPlan<'_>, Refusal> {
        let admitted = self.intent.as_ref().ok_or(Refusal::Stale)?;
        if admitted.serial != handle { return Err(Refusal::Stale); }
        if !admitted.authority_live(authority, &observation.caller,
                &observation.environment, observation.outputs, observation.now) {
            let generation = admitted.value.lease.generation;
            self.revoke(generation);
            return Err(Refusal::Revoked);
        }
        Ok(self.intent.as_ref().ok_or(Refusal::Stale)?.plan())
    }

    /// Seal actual postapply bindings, WITHOUT changing the original Frame/base.
    /// B0 is real complete untagged PARKED discovery, not retagged/replayed B1.
    /// Native must first re-PARK/clear old tags and issue authentic current claims
    /// for its immutable owned origin. A tagged old B2 is deliberately rejected.
    pub fn seal_input_epoch(
        &mut self,
        handle: u64,
        stage: &'a Stage<'a>,
        authority: &dyn AuthorityView,
        live: &Live<'a>,
        b0: &'a Batch<'a>,
    ) -> Result<(), Refusal> {
        let admitted = self.intent.as_ref().ok_or(Refusal::Stale)?;
        if !admitted.authority_live(
            authority,
            &live.caller,
            &live.environment,
            live.outputs,
            live.now,
        ) {
            let generation = admitted.value.lease.generation;
            self.revoke(generation);
            return Err(Refusal::Revoked);
        }
        if admitted.serial != handle {
            return Err(Refusal::Stale);
        }
        if b0.sequence <= self.last_batch || b0.sequence <= 0 {
            return Err(Refusal::Stale);
        }
        let admitted_at = admitted.at;
        // Observation highwater survives a refused seal too. This does not
        // certify claims, publish a tagged candidate or authorize an enable.
        self.last_batch = b0.sequence;
        self.candidate = Some(Candidate {
            key: stage.key,
            batch: b0,
        });
        if let Some(active) = &mut self.active {
            active.blocked = true;
        }
        if stage.key.epoch <= self.high_epoch
            || b0.observed_at < admitted_at
            || b0.observed_at > live.now
        {
            return Err(Refusal::Stale);
        }
        self.sync_claims(live)?;
        self.sync_geometry(live)?;
        let admitted = self.intent.as_ref().ok_or(Refusal::Stale)?;
        validate(stage, authority, live, Some(admitted))?;
        let validated = Validated {
            stage,
            outputs: live.outputs,
            children: live.children,
            staged_at: live.now,
            bootstrap_sequence: b0.sequence,
            intent_handle: handle,
        };
        validated.join(b0, true, None, live.claims, true)?;
        // Empty/removal cannot invent roots or infer a native commit/report fence.
        if stage.bindings.is_empty()
            && stage.structural_bindings.is_empty()
            && !live.applied.is_some_and(|a| {
                a.removal_committed_and_reported
                    && a.reported_sequence == b0.sequence
                    && a.key == stage.key
                    && a.origins == stage.origins
                    && a.seams == stage.seams
            })
        {
            return Err(Refusal::Incomplete);
        }
        self.high_epoch = stage.key.epoch;
        self.pending = Some(Pending {
            validated,
            dropped: None,
        });
        self.candidate = None;
        if let Some(active) = &mut self.active {
            active.blocked = true;
        }
        Ok(())
    }
}
