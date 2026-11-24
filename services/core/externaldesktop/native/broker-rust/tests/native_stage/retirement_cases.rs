//! Real core/storage calls with explicit native-fact fixtures, not SF destruction proof.
use super::*;
use external_desktop_broker_core::native_stage::storage::{CapturedLive, Checkpoint, Slot, Views};

fn observation() -> RetirementObservation<'static> {
    RetirementObservation { reported_sequence: 10, publication_serial: 20,
        main_thread_pass: 30, complete: true, present_claim_keys: &[] }
}
fn releases() -> [ReleaseProof<'static>; 3] {
    CLAIMS.map(|claim| ReleaseProof { claim, object_retired: true,
        committed_removal_fence: 9, reported_sequence: 10,
        all_referencing_submissions_fenced: true, all_epoch_streams_queues_tails_drained: true })
}

#[test]
fn exact_root_and_dependents_retire_after_real_core_revoke_without_live_or_authority() {
    let spec = stage(&REPLICAS, &BINDINGS);
    let proofs = releases();
    let next = ClaimRegistry { revision: 2, rows: &[], releases: &proofs };
    let mut machine = StageMachine::new();
    machine.stage_fixture(&spec, &authority(), &live()).unwrap();
    assert!(machine.revoke(KEY.authority_generation));
    assert_eq!(machine.phase(), Phase::Revoked);
    assert_eq!(machine.retire_claims(&next, &observation()), Ok(()));
    assert_eq!(machine.phase(), Phase::Revoked);
    assert_eq!((machine.active_key(), machine.pending_key()), (None, None));
    // The old Live also carries the now-stale registry revision, rejected
    // before stage admission. Neither refusal revives the retired generation.
    assert_eq!(machine.stage_fixture(&spec, &authority(), &live()), Err(Refusal::ClaimsChanged));
    assert_eq!(machine.phase(), Phase::Revoked);
}

#[test]
fn every_original_release_predicate_is_required_and_bad_last_member_is_atomic() {
    let spec = stage(&REPLICAS, &BINDINGS);
    let good = releases();
    let next = ClaimRegistry { revision: 2, rows: &[], releases: &good };
    for case in 0..8 {
        let mut bad = good;
        match case {
            0 => bad[2].object_retired = false,
            1 => bad[2].committed_removal_fence = 0,
            2 => bad[2].reported_sequence += 1,
            3 => bad[2].all_referencing_submissions_fenced = false,
            4 => bad[2].all_epoch_streams_queues_tails_drained = false,
            5 => bad[2].claim.authority_generation += 1,
            6 => bad[2].claim.key += 1,
            _ => bad[2].claim = bad[1].claim,
        }
        let invalid = ClaimRegistry { revision: 2, rows: &[], releases: &bad };
        let mut machine = StageMachine::new();
        machine.stage_fixture(&spec, &authority(), &live()).unwrap();
        assert!(machine.revoke(KEY.authority_generation));
        assert_eq!(machine.retire_claims(&invalid, &observation()), Err(Refusal::ClaimsChanged));
        // No partial prefix retirement or watermark advance on failure.
        assert_eq!(machine.retire_claims(&next, &observation()), Ok(()));
    }
}

#[test]
fn incomplete_unpublished_and_present_or_ambiguous_lifetime_sets_do_not_retire() {
    let spec = stage(&REPLICAS, &BINDINGS);
    let proofs = releases();
    let next = ClaimRegistry { revision: 2, rows: &[], releases: &proofs };
    for case in 0..9 {
        let mut observed = observation();
        match case {
            0 => observed.complete = false,
            1 => observed.reported_sequence = 0,
            2 => observed.publication_serial = 0,
            3 => observed.main_thread_pass = 0,
            4 => observed.present_claim_keys = &[1],
            5 => observed.present_claim_keys = &[2, 2],
            6 => observed.present_claim_keys = &[3, 2],
            7 => observed.present_claim_keys = &[100],
            _ => observed.reported_sequence = -1,
        }
        let mut machine = StageMachine::new();
        machine.stage_fixture(&spec, &authority(), &live()).unwrap();
        assert!(machine.revoke(KEY.authority_generation));
        assert_eq!(machine.retire_claims(&next, &observed), Err(Refusal::ClaimsChanged));
        assert_eq!(machine.retire_claims(&next, &observation()), Ok(()));
    }
}

#[test]
fn referenced_stage_and_partial_root_cohort_are_not_silently_closed_or_released() {
    let spec = stage(&REPLICAS, &BINDINGS);
    let proofs = releases();
    let next = ClaimRegistry { revision: 2, rows: &[], releases: &proofs };
    let invalid = ClaimRegistry { revision: 2, rows: &CLAIMS[1..], releases: &proofs[..1] };
    let mut machine = StageMachine::new();
    machine.stage_fixture(&spec, &authority(), &live()).unwrap();
    assert_eq!(machine.retire_claims(&next, &observation()), Err(Refusal::ClaimsChanged));
    assert_eq!(machine.pending_key(), Some(KEY));
    assert!(machine.revoke(KEY.authority_generation));
    assert_eq!(machine.retire_claims(&invalid, &observation()), Err(Refusal::ClaimsChanged));
    assert_eq!(machine.retire_claims(&next, &observation()), Ok(()));
}

#[test]
fn retained_rows_cannot_change_append_or_reissue_and_publication_cannot_roll_back() {
    let spec = stage(&REPLICAS, &BINDINGS);
    let proofs = releases();
    let first = ClaimRegistry { revision: 2, rows: &CLAIMS[..2], releases: &proofs[2..] };
    let second = ClaimRegistry { revision: 3, rows: &CLAIMS[..1], releases: &proofs[1..2] };
    for case in 0..5 {
        let mut observed = observation();
        match case {
            0 => observed.publication_serial -= 1,
            1 => observed.main_thread_pass -= 1,
            2 => observed.reported_sequence -= 1,
            3 => observed.present_claim_keys = &[2],
            _ => observed.complete = false,
        }
        let mut machine = StageMachine::new();
        machine.stage_fixture(&spec, &authority(), &live()).unwrap();
        assert!(machine.revoke(KEY.authority_generation));
        machine.retire_claims(&first, &observation()).unwrap();
        assert_eq!(machine.retire_claims(&second, &observed), Err(Refusal::ClaimsChanged));
        assert_eq!(machine.retire_claims(&second, &observation()), Ok(()));
        let reissue = ClaimRegistry { revision: 4, rows: &CLAIMS[..2], releases: &proofs[2..] };
        assert_eq!(machine.retire_claims(&reissue, &observation()), Err(Refusal::ClaimsChanged));
    }
}

#[test]
fn historical_root_cohort_retirement_preserves_an_unrelated_active_route() {
    let rows = [CLAIMS[0], CLAIMS[1], CLAIMS[2], other_root_claim(), other_structural(30001, 5)];
    let old = ClaimRegistry { revision: 2, rows: &rows, releases: &[] };
    let native = Live { claims: &old, ..live() };
    let spec = stage(&REPLICAS, &BINDINGS);
    let dw = windows(KEY, true);
    let ew = windows(KEY, false);
    let dropped = batch(&dw, 1);
    let enabled = batch(&ew, 2);
    let auth = authority();
    let mut machine = StageMachine::new();
    machine.stage_fixture(&spec, &auth, &native).unwrap();
    assert_eq!(machine.observe_fixture(KEY, &dropped, &auth, &native),
        Ok(Transition::EnableOwnedDrop(KEY)));
    assert_eq!(machine.observe_fixture(KEY, &enabled, &auth, &native),
        Ok(Transition::Activated(KEY)));
    let proofs = rows[3..].iter().copied().map(|claim| ReleaseProof {
        claim, object_retired: true, committed_removal_fence: 9, reported_sequence: 10,
        all_referencing_submissions_fenced: true, all_epoch_streams_queues_tails_drained: true,
    }).collect::<Vec<_>>();
    let next = ClaimRegistry { revision: 3, rows: &CLAIMS, releases: &proofs };
    let observed = RetirementObservation { present_claim_keys: &[1, 2, 3], ..observation() };
    machine.retire_claims(&next, &observed).unwrap();
    assert_eq!(machine.phase(), Phase::Active);
    assert_eq!((machine.active_key(), machine.pending_key()), (Some(KEY), None));
    let current = Live { claims: &next, ..native };
    for window in &ew {
        assert_eq!(machine.route(&window.identity, &auth, &current), Route::AdmittedValid);
    }
}

#[test]
fn retirement_keeps_allocator_watermarks_but_allows_fresh_lifetimes_for_reused_numeric_ids() {
    let rows = [CLAIMS[0], CLAIMS[1], CLAIMS[2], other_root_claim(), other_structural(30001, 5)];
    let old = ClaimRegistry { revision: 2, rows: &rows, releases: &[] };
    let spec = stage(&REPLICAS, &BINDINGS);
    let proofs = rows[3..].iter().copied().map(|claim| ReleaseProof {
        claim, object_retired: true, committed_removal_fence: 9, reported_sequence: 10,
        all_referencing_submissions_fenced: true, all_epoch_streams_queues_tails_drained: true,
    }).collect::<Vec<_>>();
    let retired = ClaimRegistry { revision: 3, rows: &CLAIMS, releases: &proofs };
    let ClaimKind::Root(root) = rows[3].kind else { unreachable!() };
    let ClaimKind::Structural(child) = rows[4].kind else { unreachable!() };
    for defect in 0..4 {
        let fresh_root = Claim { key: 6, kind: ClaimKind::Root(RootClaim {
            lifetime_key: if defect == 1 { root.lifetime_key } else { 10002 }, ..root
        }), ..rows[3] };
        let fresh_child = Claim { key: 7, kind: ClaimKind::Structural(StructuralClaim {
            root_claim_key: 6, lifetime_key: if defect == 2 { child.lifetime_key } else { 30002 },
            ..child
        }), ..rows[4] };
        let replacement = if defect == 0 {
            rows
        } else { [CLAIMS[0], CLAIMS[1], CLAIMS[2], fresh_root, fresh_child] };
        let next = ClaimRegistry { revision: 4, rows: &replacement, releases: &[] };
        let mut machine = StageMachine::new();
        machine.stage_fixture(&spec, &authority(), &Live { claims: &old, ..live() }).unwrap();
        // Explicitly close the real stage before releasing its historical peer.
        assert!(machine.revoke(KEY.authority_generation));
        machine.retire_claims(&retired, &observation()).unwrap();
        // Stage admission still checks the registry before the retired
        // generation. Fresh allocation passes that check, but cannot revive
        // the stage; old keys/lifetimes fail the earlier registry check.
        let result = machine.stage_fixture(&spec, &authority(), &Live { claims: &next, ..live() });
        if defect == 3 { assert_eq!(result, Err(Refusal::Revoked)); }
        else { assert_eq!(result, Err(Refusal::ClaimsChanged)); }
        assert_eq!(machine.phase(), Phase::Revoked);
    }
}

struct RegistryViews<'a>(&'a ClaimRegistry<'a>);
impl<'a> Views<'a> for RegistryViews<'a> {
    fn intent(&self, _: u64) -> Option<&'a Intent<'a>> { None }
    fn intent_key(&self, _: &Intent<'_>) -> Option<u64> { None }
    fn stage(&self, _: u64) -> Option<&'a Stage<'a>> { None }
    fn live(&self, _: u64) -> Option<CapturedLive<'a>> { None }
    fn batch(&self, _: u64) -> Option<&'a Batch<'a>> { None }
    fn stage_key(&self, _: &Stage<'_>) -> Option<u64> { None }
    fn live_key(&self, _: &[Output], _: &[Child]) -> Option<u64> { None }
    fn claims_key(&self, value: &ClaimRegistry<'_>) -> Option<Slot> {
        std::ptr::eq(value, self.0).then_some(Slot::Registry(9))
    }
    fn registry(&self, key: u64) -> Option<&'a ClaimRegistry<'a>> { (key == 9).then_some(self.0) }
    fn batch_key(&self, _: &Batch<'_>) -> Option<u64> { None }
}

#[test]
fn checkpoint_retains_independent_registry_not_fake_live_and_keeps_retirement_watermark() {
    let spec = stage(&REPLICAS, &BINDINGS);
    let proofs = releases();
    let first = ClaimRegistry { revision: 2, rows: &CLAIMS[..2], releases: &proofs[2..] };
    let second = ClaimRegistry { revision: 3, rows: &CLAIMS[..1], releases: &proofs[1..2] };
    let mut machine = StageMachine::new();
    machine.stage_fixture(&spec, &authority(), &live()).unwrap();
    assert!(machine.revoke(KEY.authority_generation));
    machine.retire_claims(&first, &observation()).unwrap();
    let views = RegistryViews(&first);
    let saved = Checkpoint::capture(&machine, &views).unwrap();
    assert_eq!(saved.retained_slots().collect::<Vec<_>>(), vec![Slot::Registry(9)]);
    let mut restored = saved.restore(&views).unwrap();
    assert_eq!(restored.phase(), Phase::Revoked);
    let stale = RetirementObservation { publication_serial: 19, ..observation() };
    assert_eq!(restored.retire_claims(&second, &stale), Err(Refusal::ClaimsChanged));
    assert_eq!(restored.retire_claims(&second, &observation()), Ok(()));
}
