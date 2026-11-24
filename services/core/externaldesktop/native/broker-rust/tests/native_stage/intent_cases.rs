// Real StageMachine methods and real Authority, no WMS/SF runtime claim.
use super::*;

fn intent() -> Intent<'static> {
    Intent {
        atlas_revision: KEY.atlas_revision,
        lease: stage(&REPLICAS, &BINDINGS).lease,
        expires_at: 1000,
        caller: caller(),
        current: &CURRENT,
        desired: &DESIRED,
        origins: &ORIGINS,
        seams: &SEAMS,
        outputs: &OUTPUTS,
    }
}
fn observation() -> IntentObservation<'static> {
    IntentObservation {
        caller: caller(),
        environment: live().environment,
        outputs: &OUTPUTS,
        now: 100,
    }
}
fn bootstrap<'a>(rows: &'a [Window<'a>], seq: i64) -> Batch<'a> {
    Batch {
        sequence: seq,
        observed_at: 100,
        complete: true,
        windows: rows,
        structurals: &[],
    }
}
fn untagged() -> [Window<'static>; 2] {
    windows(KEY, true).map(|row| Window {
        identity: WindowIdentity {
            tag: None,
            ..row.identity
        },
        ..row
    })
}
fn post<'a>(snapshot: &'a Snapshot<'a>) -> Live<'a> {
    Live {
        snapshot,
        applied: None,
        ..live()
    }
}

#[test]
fn explicit_renewal_keeps_original_geometry_but_requires_fresh_b0_and_higher_epoch() {
    let original = intent();
    let replacement = Intent { expires_at: 2000, ..intent() };
    let actual = Snapshot { revision: 10, ..CURRENT };
    let auth = authority();
    let mut machine = StageMachine::new();
    let handle = machine.admit_intent(&original, &auth, &observation()).unwrap();
    let spec = stage(&REPLICAS, &BINDINGS);
    let rows = untagged();
    let b0 = bootstrap(&rows, 10);
    machine.seal_input_epoch(handle, &spec, &auth, &post(&actual), &b0).unwrap();
    let fresh = IntentObservation { now: 900, ..observation() };
    machine.renew_intent(handle, &replacement, &auth, &fresh).unwrap();
    assert_eq!(machine.intent_handle(), Some(handle));
    assert_eq!(machine.pending_key(), None);
    assert_eq!(replacement.desired.base_revision, 9);
    assert_eq!(replacement.current.revision, 9);
    assert!(machine.intent_plan(handle, &auth, &fresh).is_ok());

    let next = Stage { expires_at: 2000, key: StageKey { epoch: 2, ..KEY }, ..spec };
    let ready = Live {
        now: 900,
        prepared: Some(PreparedGeometry { key: next.key, ..live().prepared.unwrap() }),
        ..post(&actual)
    };
    let old_observation = Batch { sequence: 11, ..b0 };
    assert_eq!(machine.seal_input_epoch(handle, &next, &auth, &ready, &old_observation), Err(Refusal::Stale));
    let current_b0 = Batch { sequence: 12, observed_at: 900, ..b0 };
    machine.seal_input_epoch(handle, &next, &auth, &ready, &current_b0).unwrap();
    assert_eq!(machine.pending_key(), Some(next.key));
    assert_eq!(machine.intent_handle(), Some(handle));
}

#[test]
fn old_active_deadline_cannot_revoke_a_renewed_intent_or_revive_the_old_epoch() {
    let original = intent();
    let replacement = Intent { expires_at: 2000, ..intent() };
    let actual = Snapshot { revision: 10, ..CURRENT };
    let spec = stage(&REPLICAS, &BINDINGS);
    let rows = untagged();
    let b0 = bootstrap(&rows, 10);
    let dropped = windows(KEY, true);
    let enabled = windows(KEY, false);
    let b1 = bootstrap(&dropped, 11);
    let b2 = bootstrap(&enabled, 12);
    let auth = authority();
    let mut machine = StageMachine::new();
    let handle = machine.admit_intent(&original, &auth, &observation()).unwrap();
    machine.seal_input_epoch(handle, &spec, &auth, &post(&actual), &b0).unwrap();
    let reported = |sequence, now, key| Live {
        now,
        applied: Some(AppliedGeometry { key, reported_sequence: sequence, ..live().applied.unwrap() }),
        prepared: Some(PreparedGeometry { key, ..live().prepared.unwrap() }),
        ..post(&actual)
    };
    assert_eq!(machine.observe(KEY, &b1, &auth, &reported(11, 100, KEY)), Ok(Transition::EnableOwnedDrop(KEY)));
    assert_eq!(machine.observe(KEY, &b2, &auth, &reported(12, 100, KEY)), Ok(Transition::Activated(KEY)));
    machine.renew_intent(handle, &replacement, &auth, &IntentObservation { now: 900, ..observation() }).unwrap();
    assert_eq!(machine.phase(), Phase::ActiveBlocked);
    assert_eq!(machine.active_key(), Some(KEY));
    // Past the OLD stage's deadline, independently fresh authority still lives.
    assert_eq!(machine.route(&enabled[0].identity, &auth, &reported(12, 1500, KEY)), Route::AdmittedBlocked);
    assert_eq!(machine.intent_handle(), Some(handle));
    assert_eq!(machine.active_key(), Some(KEY));
    let replay = Batch { sequence: 13, observed_at: 1500, ..b2 };
    assert_eq!(machine.observe(KEY, &replay, &auth, &reported(13, 1500, KEY)), Err(Refusal::GeometryChanged));
    assert_eq!(machine.intent_handle(), Some(handle));

    let next = Stage { expires_at: 2000, key: StageKey { epoch: 2, ..KEY }, ..spec };
    let b0 = Batch { sequence: 14, observed_at: 1500, ..b0 };
    machine.seal_input_epoch(handle, &next, &auth, &reported(14, 1500, next.key), &b0).unwrap();
    let dropped = windows(next.key, true);
    let enabled = windows(next.key, false);
    let b1 = Batch { sequence: 15, observed_at: 1500, windows: &dropped, ..b0 };
    let b2 = Batch { sequence: 16, observed_at: 1500, windows: &enabled, ..b0 };
    assert_eq!(machine.observe(next.key, &b1, &auth, &reported(15, 1500, next.key)), Ok(Transition::EnableOwnedDrop(next.key)));
    assert_eq!(machine.observe(next.key, &b2, &auth, &reported(16, 1500, next.key)), Ok(Transition::Activated(next.key)));
    assert_eq!(machine.route(&enabled[0].identity, &auth, &reported(16, 1500, next.key)), Route::AdmittedValid);
}

#[test]
fn renewal_cannot_change_geometry_or_exceed_independent_authority() {
    let original = intent();
    let changed_frame = Frame { base_revision: 10, ..DESIRED };
    let proposals = [
        Intent { expires_at: 2000, atlas_revision: KEY.atlas_revision + 1, ..intent() },
        Intent { expires_at: 2000, desired: &changed_frame, ..intent() },
        Intent { expires_at: 6000, ..intent() }, // authority opened at100 expires5100
        Intent { expires_at: 2000, outputs: &OUTPUTS[..1], ..intent() },
        Intent { expires_at: 2000, lease: Lease { generation: 43, ..intent().lease }, ..intent() },
    ];
    let auth = authority();
    let mut machine = StageMachine::new();
    let handle = machine.admit_intent(&original, &auth, &observation()).unwrap();
    for proposal in &proposals {
        assert_eq!(machine.renew_intent(handle, proposal, &auth, &observation()), Err(Refusal::Invalid));
        assert_eq!(machine.intent_handle(), Some(handle));
        assert!(machine.intent_plan(handle, &auth, &observation()).is_ok());
    }
    assert_eq!(machine.renew_intent(handle, &original, &auth, &observation()), Err(Refusal::Stale));
    assert_eq!(machine.renew_intent(handle + 1, &original, &auth, &observation()), Err(Refusal::Stale));
}

#[test]
fn renewal_never_resurrects_expired_locked_or_unplugged_authority() {
    let original = intent();
    let replacement = Intent { expires_at: 2000, ..intent() };
    let changed = [Output { incarnation: OUTPUTS[0].incarnation + 1, ..OUTPUTS[0] }, OUTPUTS[1]];
    let observations = [
        IntentObservation { now: 1000, ..observation() },
        IntentObservation { environment: Environment { locked: true, ..observation().environment }, ..observation() },
        IntentObservation { outputs: &changed, ..observation() },
        IntentObservation { now: 99, ..observation() },
    ];
    let auth = authority();
    for observed in &observations {
        let mut machine = StageMachine::new();
        let handle = machine.admit_intent(&original, &auth, &observation()).unwrap();
        assert_eq!(machine.renew_intent(handle, &replacement, &auth, observed), Err(Refusal::Revoked));
        assert_eq!(machine.intent_handle(), None);
        assert_eq!(machine.admit_intent(&replacement, &auth, &observation()), Err(Refusal::Revoked));
    }
}

#[test]
fn original_base_is_not_rebased_to_later_actual_revision_or_transform() {
    // Real resize, move AND reparent: the original independent Task was on200
    // with160x280 bounds. Desired/actual are on100 with188x300 spanning bounds.
    let before_tasks = [Task {
        display_token: 200,
        bounds: rect(100, 100, 260, 380),
        ..TASKS[0]
    }];
    let before = Snapshot {
        tasks: &before_tasks,
        ..CURRENT
    };
    let original = Intent {
        current: &before,
        ..intent()
    };
    let actual = Snapshot {
        revision: 10,
        ..CURRENT
    };
    let transform = Transform([1.0, 0.0, 0.0, 1.0, -2.0, 101.0]);
    let bindings = BINDINGS.map(|b| Binding { transform, ..b });
    let spec = Stage {
        current: &before,
        ..stage(&REPLICAS, &bindings)
    };
    let native = post(&actual);
    // This genuine old submit limitation is retained, not silently weakened.
    assert_eq!(
        StageMachine::new().stage(&spec, &authority(), &native),
        Err(Refusal::GeometryChanged)
    );
    let rows = untagged().map(|r| Window { transform, ..r });
    let b0 = bootstrap(&rows, 10);
    let mut machine = StageMachine::new();
    let auth = authority();
    let handle = machine
        .admit_intent(&original, &auth, &observation())
        .unwrap();
    assert_eq!(
        machine.seal_input_epoch(handle, &spec, &auth, &native, &b0),
        Ok(())
    );
    assert_eq!(machine.pending_key(), Some(KEY));
    assert_eq!(
        (
            original.desired.base_revision,
            original.current.revision,
            spec.current.revision
        ),
        (9, 9, 9)
    );
    assert_ne!(original.current.tasks[0].bounds, actual.tasks[0].bounds);
    assert_ne!(
        original.current.tasks[0].display_token,
        actual.tasks[0].display_token
    );
}

#[test]
fn actual_b0_is_a_sequence_floor_not_a_retagged_b1_equal_milliseconds_are_valid() {
    let original = intent();
    let spec = stage(&REPLICAS, &BINDINGS);
    let actual = Snapshot {
        revision: 10,
        ..CURRENT
    };
    let native = post(&actual);
    let rows = untagged();
    let b0 = bootstrap(&rows, 10);
    let drop_rows = windows(KEY, true);
    let b1 = bootstrap(&drop_rows, 11);
    let enable_rows = windows(KEY, false);
    let b2 = bootstrap(&enable_rows, 12);
    let auth = authority();
    let mut machine = StageMachine::new();
    let handle = machine
        .admit_intent(&original, &auth, &observation())
        .unwrap();
    machine
        .seal_input_epoch(handle, &spec, &auth, &native, &b0)
        .unwrap();
    let reported = |sequence| Live {
        applied: Some(AppliedGeometry {
            reported_sequence: sequence,
            ..live().applied.unwrap()
        }),
        ..post(&actual)
    };
    assert_eq!(
        machine.observe(KEY, &b0, &auth, &reported(10)),
        Err(Refusal::Stale)
    );
    assert_eq!(
        machine.observe(KEY, &b1, &auth, &reported(11)),
        Ok(Transition::EnableOwnedDrop(KEY))
    );
    assert_eq!(
        machine.observe(KEY, &b2, &auth, &reported(12)),
        Ok(Transition::Activated(KEY))
    );
    assert_eq!(
        machine.route(&enable_rows[0].identity, &auth, &reported(12)),
        Route::AdmittedValid
    );
    assert_eq!(original.desired.base_revision, 9);
}

#[test]
fn input_region_churn_reseals_same_intent_without_task_reapply_or_claim_retirement() {
    let original = intent();
    let actual = Snapshot {
        revision: 10,
        ..CURRENT
    };
    let spec = stage(&REPLICAS, &BINDINGS);
    let rows = untagged();
    let b0 = bootstrap(&rows, 10);
    let auth = authority();
    let mut machine = StageMachine::new();
    let handle = machine
        .admit_intent(&original, &auth, &observation())
        .unwrap();
    machine
        .seal_input_epoch(handle, &spec, &auth, &post(&actual), &b0)
        .unwrap();
    let region = [rect(1, 101, 63, 399)];
    let bindings = BINDINGS.map(|b| Binding {
        region: &region,
        ..b
    });
    let next = Stage {
        key: StageKey { epoch: 2, ..KEY },
        bindings: &bindings,
        ..spec
    };
    let next_rows = untagged().map(|w| Window {
        region: &region,
        ..w
    });
    let next_b0 = bootstrap(&next_rows, 13);
    let refreshed = Live {
        prepared: Some(PreparedGeometry {
            key: next.key,
            ..live().prepared.unwrap()
        }),
        ..post(&actual)
    };
    assert_eq!(
        machine.seal_input_epoch(handle, &next, &auth, &refreshed, &next_b0),
        Ok(())
    );
    assert_eq!(machine.intent_handle(), Some(handle));
    assert_eq!(machine.pending_key(), Some(next.key));
    assert_eq!(original.desired.base_revision, 9);
    assert_eq!(REGISTRY.rows, &CLAIMS);
}

#[test]
fn tagged_b2_partial_duplicate_foreign_and_no_channel_cannot_be_new_b0() {
    let original = intent();
    let spec = stage(&REPLICAS, &BINDINGS);
    let actual = Snapshot {
        revision: 10,
        ..CURRENT
    };
    let tagged = windows(KEY, true);
    let rows = untagged();
    let duplicate = [rows[0], rows[0]];
    let foreign = [
        Window {
            identity: WindowIdentity {
                client_window_key: 999,
                ..rows[0].identity
            },
            ..rows[0]
        },
        rows[1],
    ];
    let no_channel = [
        Window {
            identity: WindowIdentity {
                channel_key: 0,
                ..rows[0].identity
            },
            ..rows[0]
        },
        rows[1],
    ];
    for raw in [
        &tagged[..],
        &rows[..1],
        &duplicate[..],
        &foreign[..],
        &no_channel[..],
    ] {
        let b0 = bootstrap(raw, 10);
        let mut machine = StageMachine::new();
        let auth = authority();
        let handle = machine
            .admit_intent(&original, &auth, &observation())
            .unwrap();
        assert!(machine
            .seal_input_epoch(handle, &spec, &auth, &post(&actual), &b0)
            .is_err());
        assert_eq!(machine.pending_key(), None);
    }
}

#[test]
fn task_addition_minimum_or_topology_changes_require_new_intent() {
    let original = intent();
    let spec = stage(&REPLICAS, &BINDINGS);
    let rows = untagged();
    let b0 = bootstrap(&rows, 10);
    let added = [
        TASKS[0],
        Task {
            token: 8,
            z_order: 1,
            ..TASKS[0]
        },
    ];
    let minimum = [Task {
        minimum_width: 2,
        ..TASKS[0]
    }];
    let actual = Snapshot {
        revision: 10,
        ..CURRENT
    };
    let snapshots = [
        Snapshot {
            tasks: &added,
            ..actual
        },
        Snapshot {
            tasks: &minimum,
            ..actual
        },
        Snapshot {
            topology: Topology {
                revision: 3,
                ..CURRENT.topology
            },
            ..actual
        },
    ];
    for snapshot in &snapshots {
        let mut machine = StageMachine::new();
        let auth = authority();
        let handle = machine
            .admit_intent(&original, &auth, &observation())
            .unwrap();
        assert!(machine
            .seal_input_epoch(handle, &spec, &auth, &post(snapshot), &b0)
            .is_err());
        assert_eq!(machine.pending_key(), None);
    }
}

#[test]
fn owner_handle_expiry_authority_loss_and_rollback_survive_refusal() {
    let original = intent();
    let spec = stage(&REPLICAS, &BINDINGS);
    let actual = Snapshot {
        revision: 10,
        ..CURRENT
    };
    let rows = untagged();
    let b0 = bootstrap(&rows, 10);
    let auth = authority();
    let mut machine = StageMachine::new();
    let handle = machine
        .admit_intent(&original, &auth, &observation())
        .unwrap();
    assert_eq!(
        machine.seal_input_epoch(handle + 1, &spec, &auth, &post(&actual), &b0),
        Err(Refusal::Stale)
    );
    let future = Batch {
        observed_at: 101,
        ..b0
    };
    assert_eq!(
        machine.seal_input_epoch(handle, &spec, &auth, &post(&actual), &future),
        Err(Refusal::Stale)
    );
    assert_eq!(
        machine.seal_input_epoch(handle, &spec, &auth, &post(&actual), &b0),
        Err(Refusal::Stale)
    );
    let expired = Live {
        now: 1000,
        ..post(&actual)
    };
    assert_eq!(
        machine.seal_input_epoch(handle, &spec, &auth, &expired, &b0),
        Err(Refusal::Revoked)
    );
    assert_eq!(machine.intent_handle(), None);
    assert_eq!(
        machine.admit_intent(&original, &auth, &observation()),
        Err(Refusal::Revoked)
    );
}

#[test]
fn rebased_frame_or_different_exact_intent_never_reuses_admission() {
    let original = intent();
    let actual = Snapshot {
        revision: 10,
        ..CURRENT
    };
    let rows = untagged();
    let b0 = bootstrap(&rows, 10);
    let rebased = Frame {
        base_revision: 10,
        ..DESIRED
    };
    let spec = Stage {
        desired: &rebased,
        ..stage(&REPLICAS, &BINDINGS)
    };
    let native = Live {
        prepared: Some(PreparedGeometry {
            desired: &rebased,
            ..live().prepared.unwrap()
        }),
        ..post(&actual)
    };
    let auth = authority();
    let mut machine = StageMachine::new();
    let handle = machine
        .admit_intent(&original, &auth, &observation())
        .unwrap();
    assert_eq!(
        machine.seal_input_epoch(handle, &spec, &auth, &native, &b0),
        Err(Refusal::GeometryChanged)
    );
    assert_eq!(original.desired.base_revision, 9);
}

#[test]
fn invalid_replacement_preserves_intent_and_active_readback_but_valid_replacement_blocks() {
    let original = intent();
    let auth = authority();
    let mut machine = StageMachine::new();
    let handle = machine
        .admit_intent(&original, &auth, &observation())
        .unwrap();
    let bad_frame = Frame {
        base_revision: 8,
        ..DESIRED
    };
    let invalid = Intent {
        atlas_revision: 8,
        desired: &bad_frame,
        ..intent()
    };
    assert_eq!(
        machine.admit_intent(&invalid, &auth, &observation()),
        Err(Refusal::Invalid)
    );
    assert_eq!(machine.intent_handle(), Some(handle));
    let next = Intent {
        atlas_revision: 8,
        ..intent()
    };
    assert_eq!(
        machine.admit_intent(&next, &auth, &observation()),
        Ok(handle + 1)
    );
    let actual = Snapshot {
        revision: 10,
        ..CURRENT
    };
    let rows = untagged();
    let b0 = bootstrap(&rows, 10);
    assert_eq!(
        machine.seal_input_epoch(
            handle,
            &stage(&REPLICAS, &BINDINGS),
            &auth,
            &post(&actual),
            &b0
        ),
        Err(Refusal::Stale)
    );
}

#[test]
fn absent_historical_structural_is_not_current_membership_or_retirement() {
    let original = intent();
    let actual = Snapshot {
        revision: 10,
        ..CURRENT
    };
    let spec = stage(&REPLICAS, &BINDINGS);
    let rows = untagged();
    let b0 = bootstrap(&rows, 10);
    let history = Claim {
        key: 4,
        authority_generation: 42,
        kind: ClaimKind::Structural(StructuralClaim {
            lifetime_key: 20000,
            window_id: 600,
            source_layer_id: 114,
            destination: DESTINATION,
            root_claim_key: 1,
        }),
    };
    let claims = [CLAIMS[0], CLAIMS[1], CLAIMS[2], history];
    let registry = ClaimRegistry {
        revision: 2,
        rows: &claims,
        releases: &[],
    };
    let native = Live {
        claims: &registry,
        ..post(&actual)
    };
    let auth = authority();
    let mut machine = StageMachine::new();
    let handle = machine
        .admit_intent(&original, &auth, &observation())
        .unwrap();
    assert_eq!(
        machine.seal_input_epoch(handle, &spec, &auth, &native, &b0),
        Ok(())
    );
    let structural = [StructuralRow {
        identity: StructuralIdentity {
            window_id: 600,
            lifetime_key: 20000,
            destination: DESTINATION,
            tag: None,
            lineage: Some(Lineage {
                source_layer_id: 114,
                mirror_roots: &ROOTS,
            }),
        },
        transform: TRANSFORM,
        crop: REGION[0],
        region: &REGION,
        stock: StockState {
            input_config: 1,
            drop_mode: 0,
            receiver_candidate: false,
        },
        snapshot_can_receive_input: true,
        has_input_token: false,
        has_client_token: false,
        external_desktop_drop_all: true,
    }];
    let reappeared = Batch {
        sequence: 11,
        structurals: &structural,
        ..b0
    };
    let next = Stage {
        key: StageKey { epoch: 2, ..KEY },
        ..spec
    };
    // Reappearance without a current structural binding remains owned/blocked.
    let refreshed = Live {
        prepared: Some(PreparedGeometry {
            key: next.key,
            ..live().prepared.unwrap()
        }),
        ..native
    };
    assert_eq!(
        machine.seal_input_epoch(handle, &next, &auth, &refreshed, &reappeared),
        Err(Refusal::Foreign)
    );
    assert_eq!(registry.rows[3], history);
    assert!(registry.releases.is_empty());
}

#[test]
fn whole_no_row_cohort_needs_real_exact_empty_removal_fence() {
    let original = intent();
    let actual = Snapshot {
        revision: 10,
        ..CURRENT
    };
    let children = CHILDREN.map(|c| Child {
        participation: ChildParticipation::NoExportedRow,
        ..c
    });
    let spec = stage(&REPLICAS, &[]);
    let b0 = bootstrap(&[], 10);
    let native = Live {
        children: &children,
        ..post(&actual)
    };
    let auth = authority();
    let mut machine = StageMachine::new();
    let handle = machine
        .admit_intent(&original, &auth, &observation())
        .unwrap();
    assert_eq!(
        machine.seal_input_epoch(handle, &spec, &auth, &native, &b0),
        Err(Refusal::Incomplete)
    );
    let wrong = Live {
        applied: Some(AppliedGeometry {
            reported_sequence: 11,
            key: StageKey { epoch: 99, ..KEY },
            ..live().applied.unwrap()
        }),
        ..native
    };
    let newer = Batch { sequence: 11, ..b0 };
    assert_eq!(
        machine.seal_input_epoch(handle, &spec, &auth, &wrong, &newer),
        Err(Refusal::Incomplete)
    );
}

#[test]
fn fresh_locked_authority_retires_intent_before_invalid_replacement() {
    let original = intent();
    let auth = authority();
    let mut machine = StageMachine::new();
    machine
        .admit_intent(&original, &auth, &observation())
        .unwrap();
    let locked = IntentObservation {
        environment: Environment {
            locked: true,
            ..observation().environment
        },
        ..observation()
    };
    let invalid = Intent {
        atlas_revision: -1,
        ..intent()
    };
    assert_eq!(
        machine.admit_intent(&invalid, &auth, &locked),
        Err(Refusal::Revoked)
    );
    assert_eq!(machine.intent_handle(), None);
    assert_eq!(
        machine.admit_intent(&original, &auth, &observation()),
        Err(Refusal::Revoked)
    );
}

#[test]
fn malformed_replacement_outputs_are_not_independent_authority_loss() {
    let original = intent();
    let duplicate = [OUTPUTS[0], OUTPUTS[0]];
    let changed = [
        Output {
            incarnation: 99,
            ..OUTPUTS[0]
        },
        OUTPUTS[1],
    ];
    let proposals = [
        Intent {
            atlas_revision: 8,
            outputs: &[],
            ..intent()
        },
        Intent {
            atlas_revision: 8,
            outputs: &duplicate,
            ..intent()
        },
        Intent {
            atlas_revision: 8,
            outputs: &changed,
            ..intent()
        },
    ];
    let auth = authority();
    let mut machine = StageMachine::new();
    let handle = machine
        .admit_intent(&original, &auth, &observation())
        .unwrap();
    for proposal in &proposals {
        assert_eq!(
            machine.admit_intent(proposal, &auth, &observation()),
            Err(Refusal::Invalid)
        );
        assert_eq!(machine.intent_handle(), Some(handle));
    }
    // A genuinely independently observed incarnation loss IS terminal.
    let current = IntentObservation {
        outputs: &changed,
        ..observation()
    };
    assert_eq!(
        machine.admit_intent(&original, &auth, &current),
        Err(Refusal::Revoked)
    );
    assert_eq!(machine.intent_handle(), None);
}

#[test]
fn pending_task_minimum_mismatch_cannot_resume_without_new_epoch() {
    let original = intent();
    let actual = Snapshot {
        revision: 10,
        ..CURRENT
    };
    let minimum = [Task {
        minimum_width: 2,
        ..TASKS[0]
    }];
    let changed = Snapshot {
        tasks: &minimum,
        ..actual
    };
    let spec = stage(&REPLICAS, &BINDINGS);
    let rows = untagged();
    let b0 = bootstrap(&rows, 10);
    let auth = authority();
    let mut machine = StageMachine::new();
    let handle = machine
        .admit_intent(&original, &auth, &observation())
        .unwrap();
    machine
        .seal_input_epoch(handle, &spec, &auth, &post(&actual), &b0)
        .unwrap();
    assert_eq!(
        machine.reconcile(&auth, &post(&changed)),
        Err(Refusal::GeometryChanged)
    );
    assert_eq!(machine.pending_key(), None);
    // Reverting the independent Task facts does not revive the old sealed key.
    let tagged = windows(KEY, true);
    let b1 = bootstrap(&tagged, 11);
    let reported = Live {
        applied: Some(AppliedGeometry {
            reported_sequence: 11,
            ..live().applied.unwrap()
        }),
        ..post(&actual)
    };
    assert_eq!(
        machine.observe(KEY, &b1, &auth, &reported),
        Err(Refusal::Stale)
    );
    assert_eq!(machine.pending_key(), None);
    assert_eq!(machine.intent_handle(), Some(handle));
}

#[test]
fn active_mismatch_restore_and_new_tagged_callback_cannot_revive_old_epoch() {
    let original = intent();
    let actual = Snapshot {
        revision: 10,
        ..CURRENT
    };
    let changed_tasks = [Task {
        minimum_width: 2,
        ..TASKS[0]
    }];
    let changed = Snapshot {
        tasks: &changed_tasks,
        ..actual
    };
    let spec = stage(&REPLICAS, &BINDINGS);
    let rows = untagged();
    let b0 = bootstrap(&rows, 10);
    let dropped = windows(KEY, true);
    let b1 = bootstrap(&dropped, 11);
    let enabled = windows(KEY, false);
    let b2 = bootstrap(&enabled, 12);
    let auth = authority();
    let mut machine = StageMachine::new();
    let handle = machine
        .admit_intent(&original, &auth, &observation())
        .unwrap();
    machine
        .seal_input_epoch(handle, &spec, &auth, &post(&actual), &b0)
        .unwrap();
    let reported = |snapshot, sequence, key| Live {
        applied: Some(AppliedGeometry {
            key,
            reported_sequence: sequence,
            ..live().applied.unwrap()
        }),
        ..post(snapshot)
    };
    assert_eq!(
        machine.observe(KEY, &b1, &auth, &reported(&actual, 11, KEY)),
        Ok(Transition::EnableOwnedDrop(KEY))
    );
    assert_eq!(
        machine.observe(KEY, &b2, &auth, &reported(&actual, 12, KEY)),
        Ok(Transition::Activated(KEY))
    );
    assert_eq!(
        machine.reconcile(&auth, &reported(&changed, 12, KEY)),
        Err(Refusal::GeometryChanged)
    );
    assert_eq!(machine.phase(), Phase::ActiveBlocked);
    let restored = bootstrap(&enabled, 13);
    assert_eq!(
        machine.observe(KEY, &restored, &auth, &reported(&actual, 13, KEY)),
        Err(Refusal::GeometryChanged)
    );
    assert_eq!(
        machine.route(&enabled[0].identity, &auth, &reported(&actual, 13, KEY)),
        Route::AdmittedBlocked
    );
    assert_eq!(machine.active_key(), Some(KEY)); // readback/history retained, not usable.
    let next = Stage {
        key: StageKey { epoch: 2, ..KEY },
        ..spec
    };
    let new_b0 = Batch { sequence: 14, ..b0 };
    let ready = Live {
        prepared: Some(PreparedGeometry {
            key: next.key,
            ..live().prepared.unwrap()
        }),
        ..post(&actual)
    };
    assert_eq!(
        machine.seal_input_epoch(handle, &next, &auth, &ready, &new_b0),
        Ok(())
    );
    assert_eq!(machine.pending_key(), Some(next.key));
}
