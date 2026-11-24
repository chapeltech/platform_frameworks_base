//! Existing real Context/Owner/core, with fixture native retirement facts.
//! No SF destruction, transport drain or Android execution is asserted here.
use super::*;

#[test]
fn private_retirement_layout_matches_the_native_64_bit_companion() {
    if usize::BITS == 64 {
        assert_eq!(std::mem::size_of::<InputRetirement>(), 88);
        assert_eq!(std::mem::offset_of!(InputRetirement, present_claim_keys), 32);
        assert_eq!(std::mem::offset_of!(InputRetirement, registry_revision), 48);
        assert_eq!(std::mem::offset_of!(InputRetirement, claims), 56);
        assert_eq!(std::mem::offset_of!(InputRetirement, releases), 72);
    }
}

fn revoked_context() -> OwnedContext {
    let a = authority();
    let context = OwnedContext(external_desktop_stage_create());
    let mut v = Inputs::new();
    for row in &mut v.windows { row.identity.has_tag = 0; }
    let mut actual = v.current.clone(); actual[1] = 10;
    let mut out = ResultValue::default();
    with_authority_view(&a, |witness| unsafe {
        assert_eq!(external_desktop_stage_admit_intent(context.0, witness, &v.intent(), &mut out), 1);
        assert_eq!(out.refusal, 0);
        let handle = out.intent_handle;
        assert_eq!(external_desktop_stage_seal_input_epoch(context.0, witness, &v.live(&actual, 0),
            handle, &v.stage(), &v.batch(10), &mut out), 1);
        assert_eq!((out.refusal, out.has_pending), (0, 1));
    });
    unsafe { assert_eq!(external_desktop_stage_revoke(context.0, 42, &mut out), 1); }
    assert_eq!((out.phase, out.revoked), (5, 1));
    context
}
#[test]
fn inventory_reads_only_accepted_owned_registry_without_live_authority_or_mutation() {
    let empty = OwnedContext(external_desktop_stage_create());
    let (mut revision, mut count) = (99, 99);
    unsafe {
        assert_eq!(external_desktop_stage_claim_inventory(empty.0, std::ptr::null_mut(), 0,
            &mut revision, &mut count), 1);
    }
    assert_eq!((revision, count), (0, 0));
    let context = revoked_context();
    let mut keys = [u64::MAX; 4];
    (revision, count) = (99, 99);
    unsafe {
        assert_eq!(external_desktop_stage_claim_inventory(context.0, keys.as_mut_ptr(), 2,
            &mut revision, &mut count), 0);
    }
    assert_eq!((revision, count), (99, 99));
    assert_eq!(keys, [u64::MAX; 4]); // insufficient capacity writes NO prefix
    unsafe {
        assert_eq!(external_desktop_stage_claim_inventory(context.0, keys.as_mut_ptr(), keys.len(),
            &mut revision, &mut count), 1);
    }
    assert_eq!((revision, count), (1, 3));
    assert_eq!(keys, [1, 2, 3, u64::MAX]);
    let values = Inputs::new();
    let releases = [proof(values.claims[2], 20)];
    let mut result = ResultValue::default();
    unsafe {
        assert_eq!(external_desktop_stage_retire_claims(context.0,
            &request(2, 20, &values.claims[..2], &releases), &mut result), 1);
        assert_eq!(result.refusal, 0);
        keys.fill(u64::MAX);
        assert_eq!(external_desktop_stage_claim_inventory(context.0, keys.as_mut_ptr(), keys.len(),
            &mut revision, &mut count), 1);
    }
    assert_eq!((revision, count), (2, 2));
    assert_eq!(keys, [1, 2, u64::MAX, u64::MAX]);
    // No capacity admitted from unchecked pointers or an oversized foreign span.
    unsafe {
        assert_eq!(external_desktop_stage_claim_inventory(context.0, keys.as_mut_ptr(), MAX_CLAIMS + 1,
            &mut revision, &mut count), 0);
        assert_eq!(external_desktop_stage_claim_inventory(context.0, std::ptr::null_mut(), 1,
            &mut revision, &mut count), 0);
        assert_eq!(external_desktop_stage_claim_inventory(std::ptr::null(), keys.as_mut_ptr(), keys.len(),
            &mut revision, &mut count), 0);
    }
    assert_eq!((revision, count), (2, 2));
}
fn proof(claim: CClaim, sequence: i64) -> CRelease {
    CRelease { claim, object_retired: 1, removal_fence: 7, reported_sequence: sequence,
        submissions_fenced: 1, all_epoch_tails_drained: 1 }
}
fn request(revision: u64, sequence: i64, rows: &[CClaim], releases: &[CRelease]) -> InputRetirement {
    InputRetirement { reported_sequence: sequence, publication_serial: sequence as u64,
        main_thread_pass: sequence as u64, complete: 1, present_claim_keys: span(&[]),
        registry_revision: revision, claims: span(rows), releases: span(releases) }
}

#[test]
fn real_ffi_retires_after_revoke_without_live_and_owns_all_nested_registry_values() {
    let context = revoked_context();
    let mut original = Inputs::new();
    let mut out = ResultValue::default();
    let first = [proof(original.claims[2], 20)];
    unsafe {
        assert_eq!(external_desktop_stage_retire_claims(context.0,
            &request(2, 20, &original.claims[..2], &first), &mut out), 1);
    }
    assert_eq!((out.refusal, out.phase, out.has_active, out.has_pending), (0, 5, 0, 0));
    original.roots.fill(u32::MAX); drop(original); // no caller roots/rows remain alive
    let mut second = Inputs::new();
    let releases = [proof(second.claims[1], 21)];
    unsafe {
        assert_eq!(external_desktop_stage_retire_claims(context.0,
            &request(3, 21, &second.claims[..1], &releases), &mut out), 1);
    }
    assert_eq!((out.refusal, out.phase), (0, 5));
    second.roots.fill(0); drop(second);
    // More calls than MAX_SLOTS. Exact retry must keep only the accepted
    // independent registry and never re-pin a Live or leak rejected copies.
    for _ in 0..32 {
        let mut values = Inputs::new();
        let releases = [proof(values.claims[0], 22)];
        unsafe {
            assert_eq!(external_desktop_stage_retire_claims(context.0,
                &request(4, 22, &[], &releases), &mut out), 1);
        }
        assert_eq!((out.refusal, out.phase), (0, 5));
        values.roots.fill(u32::MAX); drop(values);
    }
}

#[test]
fn retirement_ffi_rejects_malformed_spans_booleans_and_incomplete_tail_then_recovers() {
    let context = revoked_context();
    let values = Inputs::new();
    let good = values.claims.iter().copied().map(|claim| proof(claim, 20)).collect::<Vec<_>>();
    let mut out = ResultValue::default();
    for defect in 0..6 {
        let mut value = request(2, 20, &[], &good);
        match defect {
            0 => value.complete = 2,
            1 => value.claims = Span { data: std::ptr::null(), len: 1 },
            2 => value.releases.len = MAX_CLAIMS + 1,
            3 => value.present_claim_keys = Span { data: std::ptr::null(), len: 1 },
            4 => value.releases = Span { data: std::ptr::null(), len: 1 },
            _ => value.present_claim_keys.len = MAX_CLAIMS + 1,
        }
        unsafe { assert_eq!(external_desktop_stage_retire_claims(context.0, &value, &mut out), 0); }
    }
    let mut bad = good.clone(); bad[2].all_epoch_tails_drained = 0;
    unsafe {
        assert_eq!(external_desktop_stage_retire_claims(context.0, &request(2, 20, &[], &bad), &mut out), 1);
    }
    assert_eq!((out.refusal, out.phase), (12, 5));
    unsafe {
        assert_eq!(external_desktop_stage_retire_claims(context.0, &request(2, 20, &[], &good), &mut out), 1);
    }
    assert_eq!((out.refusal, out.phase), (0, 5));
}
