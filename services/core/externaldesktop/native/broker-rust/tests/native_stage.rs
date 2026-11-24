#![cfg(feature = "experimental-presentations")]

#[path = "native_stage/intent_cases.rs"]
mod intent_cases;
#[path = "native_stage/retirement_cases.rs"]
mod retirement_cases;

#[test]
fn visually_present_input_disabled_replica_cannot_evade_the_frozen_frame_contract() {
    let placements = [Placement { input_enabled: false, ..PLACEMENTS[0] }];
    let desired = Frame { placements: &placements, focused_token: 0, ..DESIRED };
    let replicas = [Replica {
        geometry: Presentation { input_enabled: false, ..REPLICAS[0].geometry },
        ..REPLICAS[0]
    }];
    let spec = Stage { desired: &desired, ..stage(&replicas, &BINDINGS) };
    // This is NOT an admitted visual-only scene: the frozen frame contract
    // requires visible==input_enabled, before StageMachine can accept it.
    let actual_tasks = [Task { input_enabled: false, ..TASKS[0] }];
    let actual = Snapshot { tasks: &actual_tasks, ..CURRENT };
    let native = Live { snapshot: &actual, ..live() };
    let enabled_rows = windows(KEY, false);
    let auth = authority();
    let mut machine = StageMachine::new();
    assert_eq!(machine.stage_fixture(&spec, &auth, &live()), Err(Refusal::Invalid));
    assert_eq!(machine.phase(), Phase::Empty);
    assert_eq!(machine.active_key(), None);
    assert_eq!(machine.pending_key(), None);
    for row in &enabled_rows {
        assert_eq!(machine.route(&row.identity, &auth, &native), Route::AdmittedBlocked);
    }
}

#[test]
fn absent_child_without_surface_or_channel_remains_in_complete_roster() {
    let children = [CHILDREN[0], CHILDREN[1], Child {
        task_token: 7, child_key: 2000, source_layer_id: 0, channel_key: 0,
        client_window_key: 11, participation: ChildParticipation::NoExportedRow,
    }];
    let native = Live { children: &children, ..live() };
    let spec = stage(&REPLICAS, &BINDINGS);
    assert_eq!(StageMachine::new().stage_fixture(&spec, &authority(), &native), Ok(()));
    // Surface and channel observations are independently optional in WMS.
    // A channel can predate the first SurfaceControl, without an exported row.
    let with_channel = [children[0], children[1], Child { channel_key: 12, ..children[2] }];
    let native = Live { children: &with_channel, ..live() };
    assert_eq!(StageMachine::new().stage_fixture(&spec, &authority(), &native), Ok(()));
    let with_surface = [children[0], children[1], Child { source_layer_id: 113, ..children[2] }];
    let native = Live { children: &with_surface, ..live() };
    assert_eq!(StageMachine::new().stage_fixture(&spec, &authority(), &native), Ok(()));
}

#[test]
fn absent_child_with_retained_surface_channel_and_claim_needs_no_receiver_binding() {
    let children = [CHILDREN[0], Child {
        participation: ChildParticipation::NoExportedRow, ..CHILDREN[1]
    }];
    let native = Live { children: &children, ..live() };
    let spec = stage(&REPLICAS, &BINDINGS[..1]);
    let dropped_rows = windows(KEY, true);
    let enabled_rows = windows(KEY, false);
    let dropped = batch(&dropped_rows[..1], 1);
    let enabled = batch(&enabled_rows[..1], 2);
    let mut machine = StageMachine::new();
    let auth = authority();
    assert_eq!(machine.stage_fixture(&spec, &auth, &native), Ok(()));
    assert_eq!(machine.observe_fixture(KEY, &dropped, &auth, &native), Ok(Transition::EnableOwnedDrop(KEY)));
    assert_eq!(machine.observe_fixture(KEY, &enabled, &auth, &native), Ok(Transition::Activated(KEY)));
    assert_eq!(machine.route(&enabled_rows[0].identity, &auth, &native), Route::AdmittedValid);
    // A missing exported row is not an ownership-release proof.
    assert_eq!(machine.route(&enabled_rows[1].identity, &auth, &native), Route::AdmittedBlocked);
}

#[test]
fn absent_child_cannot_launder_an_exported_descendant_or_receiver_binding() {
    let children = [CHILDREN[0], Child {
        participation: ChildParticipation::NoExportedRow, ..CHILDREN[1]
    }];
    let native = Live { children: &children, ..live() };
    let auth = authority();
    assert!(StageMachine::new().stage_fixture(&stage(&REPLICAS, &BINDINGS), &auth, &native).is_err());
    let spec = stage(&REPLICAS, &BINDINGS[..1]);
    let mut machine = StageMachine::new();
    assert_eq!(machine.stage_fixture(&spec, &auth, &native), Ok(()));
    let rows = windows(KEY, true);
    assert_eq!(machine.observe_fixture(KEY, &batch(&rows, 1), &auth, &native), Err(Refusal::Foreign));
}

#[test]
fn changed_absent_child_participation_blocks_existing_stage_without_ordinary_fallback() {
    let children = [CHILDREN[0], Child {
        participation: ChildParticipation::NoExportedRow, ..CHILDREN[1]
    }];
    let native = Live { children: &children, ..live() };
    let spec = stage(&REPLICAS, &BINDINGS[..1]);
    let dropped_rows = windows(KEY, true);
    let enabled_rows = windows(KEY, false);
    let dropped = batch(&dropped_rows[..1], 1);
    let enabled = batch(&enabled_rows[..1], 2);
    let mut machine = StageMachine::new();
    let auth = authority();
    assert_eq!(machine.stage_fixture(&spec, &auth, &native), Ok(()));
    assert_eq!(machine.observe_fixture(KEY, &dropped, &auth, &native), Ok(Transition::EnableOwnedDrop(KEY)));
    assert_eq!(machine.observe_fixture(KEY, &enabled, &auth, &native), Ok(Transition::Activated(KEY)));
    assert_eq!(machine.route(&enabled_rows[0].identity, &auth, &live()), Route::AdmittedBlocked);
}

#[test]
fn absent_child_still_requires_real_client_unique_identity_and_total_roster_budget() {
    let base = Child { task_token: 7, child_key: 2000, source_layer_id: 0, channel_key: 0,
        client_window_key: 11, participation: ChildParticipation::NoExportedRow };
    for malformed in [Child { client_window_key: 0, ..base }, Child { child_key: 1000, ..base },
        Child { task_token: 999, ..base }, Child { participation: ChildParticipation::Receiver, ..base }] {
        let children = [CHILDREN[0], CHILDREN[1], malformed];
        assert!(StageMachine::new().stage_fixture(&stage(&REPLICAS, &BINDINGS), &authority(),
            &Live { children: &children, ..live() }).is_err());
    }
    let children: Vec<_> = (0..257).map(|i| Child { child_key: 2000+i, ..base }).collect();
    assert_eq!(StageMachine::new().stage_fixture(&stage(&REPLICAS, &[]), &authority(),
        &Live { children: &children, ..live() }), Err(Refusal::Overflow));
}

#[test]
fn structural_144_full21_shape_unknown_whole_display_outer4_is_refused() {
    structural_full21_host_scene(false);
}
#[test]
fn structural_independent_task_roots_accept_complete_host_cohort_not_actual144() {
    structural_full21_host_scene(true);
}
#[test]
fn structural_root_physical_id_cannot_gain_second_lifetime_or_destination() {
    let mut rows=CLAIMS.to_vec();
    rows.push(Claim { key: 4,authority_generation: 42,kind: ClaimKind::Root(RootClaim {
        lifetime_key: 10001,owned_root_id: 14,source: SOURCE,destination: SOURCE,
        mirror_roots: &[4,14],
    }) });
    let registry=ClaimRegistry { revision: 2,rows: &rows,releases: &[] };
    let native=Live { claims: &registry,..live() };let spec=stage(&REPLICAS,&BINDINGS);
    assert_eq!(StageMachine::new().stage_fixture(&spec,&authority(),&native),Err(Refusal::ClaimsChanged));
}

fn other_root_claim() -> Claim<'static> {
    Claim { key: 4, authority_generation: 42, kind: ClaimKind::Root(RootClaim {
        lifetime_key: 10001, owned_root_id: 99, source: SOURCE, destination: SOURCE,
        mirror_roots: &[99],
    }) }
}
fn other_structural(lifetime_key: u64, key: u64) -> Claim<'static> {
    Claim { key, authority_generation: 42, kind: ClaimKind::Structural(StructuralClaim {
        lifetime_key, window_id: 600+key as i32, source_layer_id: 700+key as u32,
        destination: SOURCE, root_claim_key: 4,
    }) }
}
fn other_receiver(lifetime_key: u64, key: u64) -> Claim<'static> {
    Claim { key, authority_generation: 42, kind: ClaimKind::Window(WindowClaim {
        lifetime_key, window_id: 600+key as i32, source_layer_id: 700+key as u32,
        channel_key: 80, client_window_key: 90, destination: SOURCE, root_claim_key: 4,
    }) }
}
#[test]
fn structural_shared_allocator_refuses_cross_kind_alias_in_other_root_both_orders() {
    let rows = [CLAIMS[0],CLAIMS[1],CLAIMS[2],other_root_claim(),other_structural(10501,5)];
    // Different actual IDs, destinations and roots do NOT create a new domain.
    let reversed = [CLAIMS[0],other_structural(10501,2),other_root_claim(),
        Claim { key: 5,..CLAIMS[1] },Claim { key: 6,..CLAIMS[2] }];
    let spec=stage(&REPLICAS,&BINDINGS);
    for rows in [&rows[..],&reversed[..]] {
        let registry=ClaimRegistry { revision: 2,rows,releases: &[] };
        let native=Live { claims: &registry,..live() };
        assert_eq!(StageMachine::new().stage_fixture(&spec,&authority(),&native),Err(Refusal::ClaimsChanged));
    }
}
#[test]
fn structural_other_root_distinct_lifetime_preserves_valid_receiver_route() {
    let rows=[CLAIMS[0],CLAIMS[1],CLAIMS[2],other_root_claim(),other_structural(30001,5)];
    let registry=ClaimRegistry { revision: 2,rows: &rows,releases: &[] };
    let native=Live { claims: &registry,..live() };
    let spec=stage(&REPLICAS,&BINDINGS);let dw=windows(KEY,true);let ew=windows(KEY,false);
    let dropped=batch(&dw,1);let enabled=batch(&ew,2);let auth=authority();
    let mut machine=StageMachine::new();
    assert_eq!(machine.stage_fixture(&spec,&auth,&native),Ok(()));
    assert_eq!(machine.observe_fixture(KEY,&dropped,&auth,&native),Ok(Transition::EnableOwnedDrop(KEY)));
    assert_eq!(machine.observe_fixture(KEY,&enabled,&auth,&native),Ok(Transition::Activated(KEY)));
    assert_eq!(machine.route(&ew[0].identity,&auth,&native),Route::AdmittedValid);
}
#[test]
fn structural_shared_allocator_never_recycles_lower_lifetime_across_kind_or_root() {
    for (first,later) in [(other_structural(30001,5),other_receiver(20000,6)),
                         (other_receiver(30001,5),other_structural(20000,6))] {
        let old=[CLAIMS[0],CLAIMS[1],CLAIMS[2],other_root_claim(),first];
        let next=[CLAIMS[0],CLAIMS[1],CLAIMS[2],other_root_claim(),first,later];
        let registry=ClaimRegistry { revision: 2,rows: &old,releases: &[] };
        let successor=ClaimRegistry { revision: 3,rows: &next,releases: &[] };
        let native=Live { claims: &registry,..live() };
        let spec=stage(&REPLICAS,&BINDINGS);let auth=authority();let mut machine=StageMachine::new();
        assert_eq!(machine.stage_fixture(&spec,&auth,&native),Ok(()));
        assert_eq!(machine.reconcile(&auth,&Live { claims: &successor,..native }),Err(Refusal::ClaimsChanged));
    }
}

fn structural_full21_host_scene(independent_task_roots: bool) {
    // EXACT21 path roster from qualified144 source SHA6e682d46..., case
    // fullPublishedBatchPreservesCandidateLineageAndStockPolicy. Geometry,
    // token absence and lifetime claims below are explicit HOST DOUBLES, NOT
    // recorded144 SF facts. Mirror's real producer21 gate is still required.
    let mut paths: [(u32, &[u32]); 21] = [
        (1,&[]),(11,&[]),(111,&[]),(12,&[]),(122,&[]),(1221,&[]),(13,&[]),(2,&[]),
        (3,&[]),(14,&[]),(11,&[14]),(111,&[14]),(15,&[]),(13,&[15]),
        (4,&[]),(3,&[4]),(14,&[4]),(11,&[4,14]),(111,&[4,14]),(15,&[4]),(13,&[4,15]),
    ];
    // The actual144 outer4 is a whole-display mirror, NOT another Task14
    // producer. Only the independent-positive double substitutes actual
    // separate Task-root114; it is explicitly NOT the actual144 scene.
    if independent_task_roots {
        for (_, roots) in &mut paths {
            if *roots == &[4u32,14][..] { *roots = &[114]; }
        }
    }
    let displays = [
        // The144 scene's original display0 is NOT admitted as a phone output.
        // Only its path shape is reused; host authority stays on external2.
        Display { token: 100, display_id: 2, bounds: rect(0,0,100,100), ..DISPLAYS[0] },
        Display { token: 200, display_id: 3, bounds: rect(0,0,400,100), ..DISPLAYS[0] },
        Display { token: 300, display_id: 4, bounds: rect(0,0,400,100), ..DISPLAYS[0] },
    ];
    let outputs: Vec<_> = displays.iter().enumerate().map(|(i,d)| Output {
        display: *d, incarnation: 11+i as u64, rotation: 0 }).collect();
    let endpoints: Vec<_> = outputs.iter().map(|o| Endpoint {
        display_token: o.display.token, incarnation: o.incarnation }).collect();
    let tasks = [Task { bounds: rect(0,0,900,100), ..TASKS[0] }];
    let current = Snapshot { topology: Topology { revision: 2, displays: &displays },
        tasks: &tasks, ..CURRENT };
    let placements = [Placement { bounds: tasks[0].bounds, ..PLACEMENTS[0] }];
    let desired = Frame { placements: &placements, ..DESIRED };
    let origins = [
        ViewportOrigin { display_token: 100, x: 0, y: 0 },
        ViewportOrigin { display_token: 200, x: 100, y: 0 },
        ViewportOrigin { display_token: 300, x: 500, y: 0 },
    ];
    let plan = external_desktop_broker_core::native_presentations::GeometryPlan::validate(&current,&desired,&origins).unwrap();
    let roots: [&[u32];2] = [&[14], &[114]];
    let replicas: Vec<_> = plan.presentations().enumerate().map(|(n,g)| Replica {
        presentation_key: 77+n as u64, geometry: g, source: endpoints[0],
        destination: endpoints[n+1], mirror_roots: roots[n], root_claim_key: 1+n as u64,
    }).collect();
    assert_eq!(replicas.len(), 2);
    let children = [CHILDREN[0]];
    let mut claims = Vec::new();
    for (n,r) in replicas.iter().enumerate() {
        claims.push(Claim { key: r.root_claim_key, authority_generation: 42,
            kind: ClaimKind::Root(RootClaim { lifetime_key: 10000+n as u64,
                owned_root_id: [14,114][n], source: r.source, destination: r.destination,
                mirror_roots: r.mirror_roots }) });
    }
    let bindings: Vec<_> = replicas.iter().map(|r| Binding {
        child_key: children[0].child_key, presentation_key: r.presentation_key,
        transform: TRANSFORM, crop: rect(0,0,400,100), region: &[], stock: STOCK,
    }).collect();
    let mut sb = Vec::new();
    let mut windows = Vec::new();
    let mut structurals = Vec::new();
    for (n,(layer,roots)) in paths.iter().enumerate() {
        let dest = endpoints[if n < 8 {0} else if n < 14 {1} else {2}];
        let id = 1000+n as i32;
        let lifetime = 30000+n as u64;
        let replica = replicas.iter().find(|r| r.destination==dest && r.mirror_roots==*roots);
        let owned = replica.is_some();
        let tag = replica.map(|r| Tag { stage: KEY, presentation_key: r.presentation_key });
        let lineage = if roots.is_empty() { None } else {
            Some(Lineage { source_layer_id: *layer, mirror_roots: roots })
        };
        if owned && *layer==111 {
            let r = replica.unwrap();
            claims.push(Claim { key: 100+n as u64, authority_generation: 42,
                kind: ClaimKind::Window(WindowClaim { lifetime_key: lifetime, window_id: id,
                    source_layer_id: *layer, channel_key: 9, client_window_key: 10,
                    destination: dest, root_claim_key: r.root_claim_key }) });

            windows.push(Window { identity: WindowIdentity { window_id: id, window_lifetime_key: lifetime,
                channel_key: 9, client_window_key: 10, destination: dest, tag, lineage },
                transform: TRANSFORM, crop: rect(0,0,400,100), region: &[], stock: STOCK, external_desktop_drop_all: true });
        } else {
            if let Some(r) = replica {
                claims.push(Claim { key: 100+n as u64, authority_generation: 42,
                    kind: ClaimKind::Structural(StructuralClaim { lifetime_key: lifetime, window_id: id,
                        source_layer_id: *layer, destination: dest, root_claim_key: r.root_claim_key }) });
                sb.push(StructuralBinding { claim_key: 100+n as u64, presentation_key: r.presentation_key,
                    transform: TRANSFORM, crop: rect(0,0,400,100), region: &[],
                    stock: STRUCTURAL_STOCK, snapshot_can_receive_input: true });
            }
            structurals.push(StructuralRow { identity: StructuralIdentity { window_id: id,
                lifetime_key: lifetime, destination: dest, tag, lineage }, transform: TRANSFORM,
                crop: rect(0,0,400,100), region: &[], stock: STRUCTURAL_STOCK,
                snapshot_can_receive_input: true, has_input_token: false, has_client_token: false,
                external_desktop_drop_all: true });
        }
    }
    claims.sort_by_key(|c| c.key);
    let registry = ClaimRegistry { revision: 1, rows: &claims, releases: &[] };
    assert_eq!(windows.len()+structurals.len(),21);
    assert_eq!(windows.len(),if independent_task_roots {2} else {1});
    assert_eq!(sb.len(),if independent_task_roots {2} else {1});
    let spec = Stage { current: &current, desired: &desired, origins: &origins,
        replicas: &replicas, bindings: &bindings, structural_bindings: &sb, seams: &[],
        ..stage(&[],&[]) };
    let snapshot = Topology { revision: 2, displays: &displays };
    let environment = Environment { topology: snapshot, ..live().environment };
    let native = Live { environment, outputs: &outputs, children: &children, snapshot: &current,
        prepared: Some(PreparedGeometry { key: KEY, desired: &desired, origins: &origins, seams: &[] }),
        applied: Some(AppliedGeometry { key: KEY, reported_sequence: 2, origins: &origins, seams: &[],
            removal_committed_and_reported: true }), claims: &registry, ..live() };
    let mut auth = Authority::new("android.externaldesktop.authenticated", [0xab;32],42).unwrap();
    auth.open(&caller(), &environment, external_desktop_broker_core::API_VERSION,100).unwrap();
    let dropped = Batch { sequence: 1, observed_at: 100, complete: true, windows: &windows, structurals: &structurals };
    let enabled_windows: Vec<_> = windows.iter().map(|w| Window { external_desktop_drop_all: false, ..*w }).collect();
    let enabled_structurals: Vec<_> = structurals.iter().map(|r| StructuralRow { external_desktop_drop_all: false, ..*r }).collect();
    let enabled = Batch { sequence: 2, windows: &enabled_windows, structurals: &enabled_structurals, ..dropped };
    let mut machine = StageMachine::new();
    assert_eq!(machine.stage_fixture(&spec, &auth, &native),Ok(()));
    let observed = machine.observe_fixture(KEY,&dropped,&auth,&native);
    if !independent_task_roots {
        assert_eq!(observed,Err(Refusal::Foreign)); // root14 under UNKNOWN outer4
        assert_ne!(machine.phase(),Phase::Active);
        return;
    }
    assert_eq!(observed,Ok(Transition::EnableOwnedDrop(KEY)));
    assert_eq!(machine.observe_fixture(KEY,&enabled,&auth,&native),Ok(Transition::Activated(KEY)));
}

use external_desktop_broker_core::authority::{Caller, IdentityCheck};
use external_desktop_broker_core::layout::Rect;
use external_desktop_broker_core::native_authority::{Authority, Environment, Lease};
use external_desktop_broker_core::native_frame::{Display, Frame, Placement, Snapshot, Task, Topology};
use external_desktop_broker_core::native_presentations::{Presentation, ViewportOrigin};
use external_desktop_broker_core::native_stage::*;

const fn rect(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
    Rect {
        left,
        top,
        right,
        bottom,
    }
}

 // Structural values below are host doubles, not C++ lifetime issuers or
 // captured SF facts. The separate21-row control labels its source provenance.
const STRUCTURAL_STOCK: StockState = StockState { input_config: 1, drop_mode: 2, receiver_candidate: false };
fn structural_claims() -> [Claim<'static>; 5] {
    [CLAIMS[0], CLAIMS[1], CLAIMS[2],
        Claim { key: 4, authority_generation: 42, kind: ClaimKind::Structural(StructuralClaim {
            lifetime_key: 20001, window_id: 601, source_layer_id: 12,
            destination: DESTINATION, root_claim_key: 1 }) },
        Claim { key: 5, authority_generation: 42, kind: ClaimKind::Structural(StructuralClaim {
            lifetime_key: 20002, window_id: 602, source_layer_id: 122,
            destination: DESTINATION, root_claim_key: 1 }) }]
}
fn structural_bindings() -> [StructuralBinding<'static>; 2] {
    [4, 5].map(|claim_key| StructuralBinding {
        claim_key, presentation_key: 77, transform: TRANSFORM, crop: REGION[0], region: &REGION,
        stock: STRUCTURAL_STOCK,
        // TRUE is deliberate: SF canReceiveInput is not channel routability.
        snapshot_can_receive_input: true,
    })
}
fn structural_rows(dropped: bool) -> [StructuralRow<'static>; 2] {
    [0, 1].map(|n| StructuralRow {
        identity: StructuralIdentity { window_id: 601+n, lifetime_key: 20001+n as u64,
            destination: DESTINATION, tag: Some(Tag { stage: KEY, presentation_key: 77 }),
            lineage: Some(Lineage { source_layer_id: [12,122][n as usize], mirror_roots: &ROOTS }) },
        transform: TRANSFORM, crop: REGION[0], region: &REGION, stock: STRUCTURAL_STOCK,
        snapshot_can_receive_input: true, has_input_token: false, has_client_token: false,
        external_desktop_drop_all: dropped,
    })
}
#[test]
fn structural_complete_join_uses_same_drop_enable_and_never_routes_as_receiver() {
    let claims = structural_claims();
    let registry = ClaimRegistry { revision: 2, rows: &claims, releases: &[] };
    let bindings = structural_bindings();
    let spec = Stage { structural_bindings: &bindings, ..stage(&REPLICAS, &BINDINGS) };
    let dropped_rows = structural_rows(true);
    let enabled_rows = structural_rows(false);
    let dw = windows(KEY, true);
    let ew = windows(KEY, false);
    let dropped = Batch { structurals: &dropped_rows, ..batch(&dw, 1) };
    let enabled = Batch { structurals: &enabled_rows, ..batch(&ew, 2) };
    let native = Live { claims: &registry, ..live() };
    let auth = authority();
    let mut machine = StageMachine::new();
    assert_eq!(machine.stage_fixture(&spec, &auth, &native), Ok(()));
    assert_eq!(machine.observe_fixture(KEY, &dropped, &auth, &native), Ok(Transition::EnableOwnedDrop(KEY)));
    assert_eq!(machine.observe_fixture(KEY, &enabled, &auth, &native), Ok(Transition::Activated(KEY)));
    assert_eq!(machine.route(&ew[0].identity, &auth, &native), Route::AdmittedValid);
    let disguised = WindowIdentity {
        window_id: 601, window_lifetime_key: 20001, channel_key: 9, client_window_key: 10,
        destination: DESTINATION, tag: dropped_rows[0].identity.tag,
        lineage: dropped_rows[0].identity.lineage,
    };
    assert_eq!(machine.route(&disguised, &auth, &native), Route::AdmittedBlocked);
}
#[test]
fn structural_missing_duplicate_foreign_nested_geometry_stock_and_tokens_fail_closed() {
    let claims = structural_claims();
    let registry = ClaimRegistry { revision: 2, rows: &claims, releases: &[] };
    let bindings = structural_bindings();
    let spec = Stage { structural_bindings: &bindings, ..stage(&REPLICAS, &BINDINGS) };
    let dw = windows(KEY, true);
    let native = Live { claims: &registry, ..live() };
    let auth = authority();
    let mut cases = Vec::new();
    cases.push(structural_rows(true)[..1].to_vec()); // absent owned descendant
    cases.push(vec![structural_rows(true)[0]; 2]); // duplicate
    for change in 0..14 {
        let mut rows = structural_rows(true);
        match change {
            0 => rows[0].identity.lifetime_key += 1,
            1 => rows[0].identity.lineage.as_mut().unwrap().source_layer_id += 1,
            2 => rows[0].identity.destination.incarnation += 1,
            3 => rows[0].identity.tag.as_mut().unwrap().stage.epoch += 1,
            4 => rows[0].identity.lineage.as_mut().unwrap().mirror_roots = &[3,14,55],
            5 => rows[0].transform.0[4] += 1.0,
            6 => rows[0].crop.right -= 1,
            7 => rows[0].region = &[],
            8 => rows[0].stock.drop_mode ^= 1,
            9 => rows[0].stock.input_config ^= 2,
            10 => rows[0].snapshot_can_receive_input = false,
            11 => rows[0].has_input_token = true, // NO_INPUT_CHANNEL is NOT exemption
            12 => rows[0].has_client_token = true,
            13 => rows[0].stock.receiver_candidate = true,
            _ => unreachable!(),
        }
        cases.push(rows.to_vec());
    }
    for rows in &cases {
        let observed = Batch { structurals: rows, ..batch(&dw, 1) };
        let mut machine = StageMachine::new();
        assert_eq!(machine.stage_fixture(&spec, &auth, &native), Ok(()));
        assert!(machine.observe_fixture(KEY, &observed, &auth, &native).is_err());
        assert_ne!(machine.phase(), Phase::Active);
    }
}
#[test]
fn structural_unknown_channel_row_cannot_hide_beneath_owned_root() {
    let claims = structural_claims();
    let registry = ClaimRegistry { revision: 2, rows: &claims, releases: &[] };
    let bindings = structural_bindings();
    let spec = Stage { structural_bindings: &bindings, ..stage(&REPLICAS, &BINDINGS) };
    let sr = structural_rows(true);
    let mut dw = windows(KEY, true).to_vec();
    let mut foreign = dw[0];
    foreign.identity.window_id = 999;
    foreign.identity.window_lifetime_key = 99999;
    foreign.identity.tag = None;
    foreign.identity.lineage.as_mut().unwrap().source_layer_id = 999;
    dw.push(foreign);
    let observed = Batch { structurals: &sr, ..batch(&dw, 1) };
    let native = Live { claims: &registry, ..live() };
    let mut machine = StageMachine::new();
    assert_eq!(machine.stage_fixture(&spec, &authority(), &native), Ok(()));
    assert_eq!(machine.observe_fixture(KEY, &observed, &authority(), &native), Err(Refusal::Foreign));
}
#[test]
fn structural_expected_bindings_cannot_be_omitted_or_given_receiver_claim() {
    let claims = structural_claims();
    let registry = ClaimRegistry { revision: 2, rows: &claims, releases: &[] };
    let bindings = structural_bindings();
    let native = Live { claims: &registry, ..live() };
    let omitted = Stage { structural_bindings: &bindings[..1], ..stage(&REPLICAS, &BINDINGS) };
    assert_eq!(StageMachine::new().stage_fixture(&omitted, &authority(), &native), Err(Refusal::Incomplete));
    let bad = [StructuralBinding { claim_key: 2, ..bindings[0] }, bindings[1]];
    let spec = Stage { structural_bindings: &bad, ..stage(&REPLICAS, &BINDINGS) };
    assert_eq!(StageMachine::new().stage_fixture(&spec, &authority(), &native), Err(Refusal::Foreign));
    // Matching scalar geometry/config cannot launder a channel-bearing type.
    let bad = [StructuralBinding { stock: StockState { input_config: 0,
        ..STRUCTURAL_STOCK }, ..bindings[0] },bindings[1]];
    let spec = Stage { structural_bindings: &bad, ..stage(&REPLICAS,&BINDINGS) };
    assert_eq!(StageMachine::new().stage_fixture(&spec,&authority(),&native),Err(Refusal::Foreign));
}
#[test]
fn structural_root_claim_still_covers_nested_and_cross_kind_duplicates() {
    let mut claims = structural_claims().to_vec();
    claims.push(Claim { key: 6, authority_generation: 42, kind: ClaimKind::Root(RootClaim {
        lifetime_key: 10001, owned_root_id: 3, ..match CLAIMS[0].kind {
            ClaimKind::Root(r) => r, _ => unreachable!() } }) });
    let registry = ClaimRegistry { revision: 2, rows: &claims, releases: &[] };
    let bindings = structural_bindings();
    let spec = Stage { structural_bindings: &bindings, ..stage(&REPLICAS, &BINDINGS) };
    let sr = structural_rows(true);
    let dw = windows(KEY, true);
    let observed = Batch { structurals: &sr, ..batch(&dw, 1) };
    let native = Live { claims: &registry, ..live() };
    let mut machine = StageMachine::new();
    assert_eq!(machine.stage_fixture(&spec, &authority(), &native), Ok(()));
    assert_eq!(machine.observe_fixture(KEY, &observed, &authority(), &native), Err(Refusal::Foreign));
    let mut duplicate = structural_rows(true);
    duplicate[0].identity.window_id = 501;
    let observed = Batch { structurals: &duplicate, ..batch(&dw, 1) };
    let mut machine = StageMachine::new();
    assert_eq!(machine.stage_fixture(&spec, &authority(), &native), Ok(()));
    assert_eq!(machine.observe_fixture(KEY, &observed, &authority(), &native), Err(Refusal::Ambiguous));
}
#[test]
fn structural_lifetime_does_not_include_geometry_or_allow_claim_mutation() {
    let claims = structural_claims();
    let registry = ClaimRegistry { revision: 2, rows: &claims, releases: &[] };
    let mut bindings = structural_bindings();
    bindings[0].crop = rect(0,0,0,0); // empty structural geometry is legitimate
    bindings[0].region = &[];
    bindings[0].transform = Transform([0.0; 6]); // not a receiver inverse
    let spec = Stage { structural_bindings: &bindings, ..stage(&REPLICAS, &BINDINGS) };
    let native = Live { claims: &registry, ..live() };
    let mut machine = StageMachine::new();
    assert_eq!(machine.stage_fixture(&spec, &authority(), &native), Ok(()));
    let mut changed = claims;
    if let ClaimKind::Structural(ref mut c) = changed[3].kind { c.window_id += 1; }
    let new_registry = ClaimRegistry { revision: 3, rows: &changed, releases: &[] };
    assert_eq!(machine.reconcile(&authority(), &Live { claims: &new_registry, ..native }), Err(Refusal::ClaimsChanged));
}
#[test]
fn structural_combined_row_and_rect_bounds_are_shared_with_receivers() {
    let claims = structural_claims();
    let registry = ClaimRegistry { revision: 2, rows: &claims, releases: &[] };
    let bindings = structural_bindings();
    let spec = Stage { structural_bindings: &bindings, ..stage(&REPLICAS, &BINDINGS) };
    let sr = vec![structural_rows(true)[0]; MAX_BINDINGS-1];
    let dw = windows(KEY, true);
    let observed = Batch { structurals: &sr, ..batch(&dw, 1) };
    let native = Live { claims: &registry, ..live() };
    let mut machine = StageMachine::new();
    assert_eq!(machine.stage_fixture(&spec, &authority(), &native), Ok(()));
    assert_eq!(machine.observe_fixture(KEY, &observed, &authority(), &native), Err(Refusal::Overflow));
}
#[test]
fn structural_omission_never_retires_stable_lifetime() {
    let claims = structural_claims();
    let registry = ClaimRegistry { revision: 2, rows: &claims, releases: &[] };
    let bindings = structural_bindings();
    let spec = Stage { structural_bindings: &bindings, ..stage(&REPLICAS, &BINDINGS) };
    let native = Live { claims: &registry, ..live() };
    let mut machine = StageMachine::new();
    assert_eq!(machine.stage_fixture(&spec, &authority(), &native), Ok(()));
    let successor = ClaimRegistry { revision: 3, rows: &claims[..3], releases: &[] };
    assert_eq!(machine.reconcile(&authority(), &Live { claims: &successor, ..native }), Err(Refusal::ClaimsChanged));
}
const DISPLAYS: [Display; 2] = [
    Display {
        token: 100,
        display_id: 2,
        bounds: rect(0, 0, 1024, 768),
        density_dpi: 160,
        secure: true,
        shell_generation: 42,
    },
    Display {
        token: 200,
        display_id: 3,
        bounds: rect(0, 0, 1280, 720),
        density_dpi: 320,
        secure: true,
        shell_generation: 42,
    },
];
const OUTPUTS: [Output; 2] = [
    Output {
        display: DISPLAYS[0],
        incarnation: 11,
        rotation: 0,
    },
    Output {
        display: DISPLAYS[1],
        incarnation: 22,
        rotation: 0,
    },
];
const SOURCE: Endpoint = Endpoint {
    display_token: 100,
    incarnation: 11,
};
const DESTINATION: Endpoint = Endpoint {
    display_token: 200,
    incarnation: 22,
};
const ORIGINS: [ViewportOrigin; 2] = [
    ViewportOrigin {
        display_token: 100,
        x: 0,
        y: 0,
    },
    ViewportOrigin {
        display_token: 200,
        x: 1024,
        y: 0,
    },
];
const TASKS: [Task; 1] = [Task {
    token: 7,
    display_token: 100,
    bounds: rect(900, 100, 1088, 400),
    minimum_width: 1,
    minimum_height: 1,
    resizable: true,
    visible: true,
    input_enabled: true,
    z_order: 0,
}];
const PLACEMENTS: [Placement; 1] = [Placement {
    token: 7,
    destination_display_token: 100,
    bounds: rect(900, 100, 1088, 400),
    visible: true,
    input_enabled: true,
    z_order: 0,
}];
static CURRENT: Snapshot<'static> = Snapshot {
    generation: 42,
    revision: 9,
    topology: Topology {
        revision: 2,
        displays: &DISPLAYS,
    },
    tasks: &TASKS,
};
static DESIRED: Frame<'static> = Frame {
    generation: 42,
    base_revision: 9,
    topology_revision: 2,
    focused_display_token: 100,
    focused_token: 7,
    placements: &PLACEMENTS,
    shell_regions: &[],
};
const CHILDREN: [Child; 2] = [
    Child {
        task_token: 7,
        child_key: 1000,
        source_layer_id: 111,
        channel_key: 9,
        client_window_key: 10,
        participation: ChildParticipation::Receiver,
    },
    // Deliberately shares BOTH tokens. Source layer and observed ID disambiguate.
    Child {
        task_token: 7,
        child_key: 1001,
        source_layer_id: 112,
        channel_key: 9,
        client_window_key: 10,
        participation: ChildParticipation::Receiver,
    },
];
const ROOTS: [u32; 2] = [3, 14];
const REGION: [Rect; 1] = [rect(0, 100, 64, 400)];
const STOCK: StockState = StockState {
    input_config: 0x200,
    drop_mode: 0,
    receiver_candidate: true,
};
const TRANSFORM: Transform = Transform([1.0, 0.0, 0.0, 1.0, 0.0, 100.0]);
const KEY: StageKey = StageKey {
    authority_generation: 42,
    atlas_revision: 7,
    geometry_revision: 10,
    epoch: 1,
};
const REPLICAS: [Replica<'static>; 1] = [Replica {
    presentation_key: 77,
    geometry: Presentation {
        task_token: 7,
        owning_display_token: 100,
        destination_display_token: 200,
        source: rect(124, 0, 188, 300),
        destination: rect(0, 100, 64, 400),
        input_enabled: true,
        z_order: 0,
    },
    source: SOURCE,
    destination: DESTINATION,
    mirror_roots: &ROOTS,
    root_claim_key: 1,
}];
const BINDINGS: [Binding<'static>; 2] = [binding(1000), binding(1001)];
const SEAMS: [Seam; 1] = [Seam {
    source: SOURCE,
    destination: DESTINATION,
    edge: Edge::Right,
    start: 0,
    end: 720,
}];
const CLAIMS: [Claim<'static>; 3] = [
    Claim {
        key: 1,
        authority_generation: 42,
        kind: ClaimKind::Root(RootClaim {
            lifetime_key: 10000,
            owned_root_id: 14,
            source: SOURCE,
            destination: DESTINATION,
            mirror_roots: &ROOTS,
        }),
    },
    Claim {
        key: 2,
        authority_generation: 42,
        kind: ClaimKind::Window(WindowClaim {
            lifetime_key: 10501,
            window_id: 501,
            source_layer_id: 111,
            channel_key: 9,
            client_window_key: 10,
            destination: DESTINATION,
            root_claim_key: 1,
        }),
    },
    Claim {
        key: 3,
        authority_generation: 42,
        kind: ClaimKind::Window(WindowClaim {
            lifetime_key: 10502,
            window_id: 502,
            source_layer_id: 112,
            channel_key: 9,
            client_window_key: 10,
            destination: DESTINATION,
            root_claim_key: 1,
        }),
    },
];
static REGISTRY: ClaimRegistry<'static> = ClaimRegistry {
    revision: 1,
    rows: &CLAIMS,
    releases: &[],
};

const fn binding(child_key: u64) -> Binding<'static> {
    Binding {
        child_key,
        presentation_key: 77,
        transform: TRANSFORM,
        crop: REGION[0],
        region: &REGION,
        stock: STOCK,
    }
}
fn caller() -> Caller<'static> {
    Caller {
        uid: 10152,
        user_id: 0,
        package_name: "android.externaldesktop.authenticated",
        signer_sha256: [0xab; 32],
        shared_uid: false,
    }
}
fn live() -> Live<'static> {
    Live {
        caller: caller(),
        environment: Environment {
            active_user_id: 0,
            user_enabled: true,
            locked: false,
            topology: Topology {
                revision: 2,
                displays: &DISPLAYS,
            },
        },
        outputs: &OUTPUTS,
        children: &CHILDREN,
        snapshot: &CURRENT,
        prepared: Some(PreparedGeometry {
            key: KEY,
            desired: &DESIRED,
            origins: &ORIGINS,
            seams: &SEAMS,
        }),
        applied: Some(AppliedGeometry {
            key: KEY,
            reported_sequence: 2,
            origins: &ORIGINS,
            seams: &SEAMS,
            removal_committed_and_reported: true,
        }),
        claims: &REGISTRY,
        now: 100,
    }
}
fn live_report(sequence: i64) -> Live<'static> {
    Live {
        applied: Some(AppliedGeometry {
            reported_sequence: sequence,
            ..live().applied.unwrap()
        }),
        ..live()
    }
}
fn authority() -> Authority<'static> {
    let mut authority = Authority::new("android.externaldesktop.authenticated", [0xab; 32], 42).unwrap();
    authority
        .open(&caller(), &live().environment, external_desktop_broker_core::API_VERSION, 100)
        .unwrap();
    authority
}
fn stage<'a>(replicas: &'a [Replica<'a>], bindings: &'a [Binding<'a>]) -> Stage<'a> {
    Stage {
        key: KEY,
        lease: Lease {
            generation: 42,
            uid: 10152,
            user_id: 0,
        },
        expires_at: 1000,
        current: &CURRENT,
        desired: &DESIRED,
        origins: &ORIGINS,
        replicas,
        bindings,
        structural_bindings: &[],
        seams: &SEAMS,
    }
}
fn window(child: Child, id: i32, key: StageKey, dropped: bool) -> Window<'static> {
    Window {
        identity: WindowIdentity {
            window_id: id,
            window_lifetime_key: 10000 + id as u64,
            channel_key: child.channel_key,
            client_window_key: child.client_window_key,
            destination: DESTINATION,
            tag: Some(Tag {
                stage: key,
                presentation_key: 77,
            }),
            lineage: Some(Lineage {
                source_layer_id: child.source_layer_id,
                mirror_roots: &ROOTS,
            }),
        },
        transform: TRANSFORM,
        crop: REGION[0],
        region: &REGION,
        stock: STOCK,
        external_desktop_drop_all: dropped,
    }
}
fn windows(key: StageKey, dropped: bool) -> [Window<'static>; 2] {
    [
        window(CHILDREN[0], 501, key, dropped),
        window(CHILDREN[1], 502, key, dropped),
    ]
}
fn batch<'a>(windows: &'a [Window<'a>], sequence: i64) -> Batch<'a> {
    Batch {
        sequence,
        observed_at: 100,
        complete: true,
        windows,
        structurals: &[],
    }
}
fn activate<'a>(
    machine: &mut StageMachine<'a>,
    spec: &'a Stage<'a>,
    dropped: &'a Batch<'a>,
    enabled: &'a Batch<'a>,
    authority: &dyn AuthorityView,
) {
    assert_eq!(machine.stage_fixture(spec, authority, &live()), Ok(()));
    assert_eq!(
        machine.observe_fixture(spec.key, dropped, authority, &live()),
        Ok(Transition::EnableOwnedDrop(spec.key))
    );
    assert_eq!(
        machine.observe_fixture(spec.key, enabled, authority, &live()),
        Ok(Transition::Activated(spec.key))
    );
}

// Existing focused table/authority controls model a cooperative native WMS
// preparing the specified successor and publishing the callback fence. They do
// NOT synthesize a fresh Snapshot from Stage.current. Dedicated witness-order
// and stale-geometry regressions below call the real methods directly.
trait FixtureMachine<'a> {
    fn stage_fixture(
        &mut self,
        spec: &'a Stage<'a>,
        auth: &dyn AuthorityView,
        live: &Live<'a>,
    ) -> Result<(), Refusal>;
    fn observe_fixture(
        &mut self,
        key: StageKey,
        batch: &'a Batch<'a>,
        auth: &dyn AuthorityView,
        live: &Live<'a>,
    ) -> Result<Transition, Refusal>;
}
impl<'a> FixtureMachine<'a> for StageMachine<'a> {
    fn stage_fixture(
        &mut self,
        spec: &'a Stage<'a>,
        auth: &dyn AuthorityView,
        live: &Live<'a>,
    ) -> Result<(), Refusal> {
        let native = Live {
            prepared: Some(PreparedGeometry {
                key: spec.key,
                desired: spec.desired,
                origins: spec.origins,
                seams: spec.seams,
            }),
            ..*live
        };
        self.stage(spec, auth, &native)
    }
    fn observe_fixture(
        &mut self,
        key: StageKey,
        batch: &'a Batch<'a>,
        auth: &dyn AuthorityView,
        live: &Live<'a>,
    ) -> Result<Transition, Refusal> {
        let actual = live.applied.unwrap();
        let native = Live {
            applied: Some(AppliedGeometry {
                key: self
                    .pending_key()
                    .or(self.active_key())
                    .unwrap_or(actual.key),
                reported_sequence: batch.sequence.max(1),
                ..actual
            }),
            ..*live
        };
        self.observe(key, batch, auth, &native)
    }
}

// A public-value double for a FUTURE private WMS lease borrow, not its actual
// producer or an issuer. It borrows an already chosen Lease, identity pin and
// topology; there is deliberately no open/renew/generation allocator here.
#[derive(Clone, Copy)]
struct BorrowedWmsLease<'a> {
    identity: &'a IdentityCheck<'static>,
    lease: &'a Lease,
    topology: Option<Topology<'a>>,
    observed_at: i64,
    expires: i64,
    token_current: bool,
}

impl AuthorityView for BorrowedWmsLease<'_> {
    fn allowed(&self, caller: &Caller<'_>, active_user: i32) -> bool {
        self.identity.allowed(caller, active_user)
    }

    fn owns(&self, caller: &Caller<'_>, generation: i64, now: i64) -> bool {
        self.token_current
            && self.observed_at >= 0
            && now >= self.observed_at
            && now < self.expires
            && generation == self.lease.generation
            && caller.uid == self.lease.uid
            && self.identity.allowed(caller, self.lease.user_id)
    }

    fn covers_until(&self, caller: &Caller<'_>, generation: i64, now: i64, expires_at: i64) -> bool {
        expires_at > now && expires_at <= self.expires && self.owns(caller, generation, now)
    }

    fn topology(&self) -> Option<Topology<'_>> {
        self.topology
    }
}

fn borrowed_wms_lease<'a>(
    identity: &'a IdentityCheck<'static>,
    lease: &'a Lease,
) -> BorrowedWmsLease<'a> {
    BorrowedWmsLease {
        identity,
        lease,
        topology: Some(CURRENT.topology),
        observed_at: 100,
        expires: 1000,
        token_current: true,
    }
}

#[test]
fn authority_view_delegates_existing_identity_lease_and_topology_exactly() {
    let mut auth = authority();
    {
        let view: &dyn AuthorityView = &auth;
        for case in 0..5 {
            let mut who = caller();
            match case {
                1 => who.uid += 1,
                2 => who.signer_sha256[0] ^= 1,
                3 => who.package_name = "foreign.package",
                4 => who.shared_uid = true,
                _ => {}
            }
            for user in [0, 1] {
                assert_eq!(view.allowed(&who, user), auth.allowed(&who, user));
            }
            for generation in [41, 42, 43] {
                for now in [99, 100, 5099, 5100] {
                    assert_eq!(
                        view.owns(&who, generation, now),
                        auth.owns(&who, generation, now)
                    );
                }
            }
        }
        let old = auth.topology().unwrap();
        let borrowed = view.topology().unwrap();
        assert_eq!(borrowed.revision, old.revision);
        assert_eq!(borrowed.displays, old.displays);
    }
    assert!(auth.client_died(42));
    let view: &dyn AuthorityView = &auth;
    assert!(!view.owns(&caller(), 42, 100));
    assert!(view.topology().is_none());
}

#[test]
fn both_authority_views_drive_the_same_two_phase_route_and_terminal_revoke() {
    let auth = authority();
    let pin = IdentityCheck::new("android.externaldesktop.authenticated", [0xab; 32]).unwrap();
    let spec = stage(&REPLICAS, &BINDINGS);
    let borrowed = borrowed_wms_lease(&pin, &spec.lease);
    let dropped_rows = windows(KEY, true);
    let enabled_rows = windows(KEY, false);
    let dropped = batch(&dropped_rows, 1);
    let enabled = batch(&enabled_rows, 2);
    for view in [&auth as &dyn AuthorityView, &borrowed] {
        let mut machine = StageMachine::new();
        activate(&mut machine, &spec, &dropped, &enabled, view);
        assert_eq!(machine.phase(), Phase::Active);
        assert_eq!(
            machine.route(&enabled_rows[0].identity, view, &live()),
            Route::AdmittedValid
        );
        assert!(machine.revoke(42));
        assert_eq!(machine.phase(), Phase::Revoked);
        assert_eq!(machine.active_key(), None);
        assert_eq!(machine.pending_key(), None);
        assert_eq!(
            machine.stage_fixture(&spec, view, &live()),
            Err(Refusal::Revoked)
        );
        assert_eq!(
            machine.route(&enabled_rows[0].identity, view, &live()),
            Route::AdmittedBlocked
        );
    }
}

#[test]
fn borrowed_authority_view_rejects_wrong_caller_signer_uid_user_and_generation() {
    let pin = IdentityCheck::new("android.externaldesktop.authenticated", [0xab; 32]).unwrap();
    let spec = stage(&REPLICAS, &BINDINGS);
    let borrowed = borrowed_wms_lease(&pin, &spec.lease);
    for case in 0..6 {
        let mut bad = live();
        match case {
            0 => bad.caller.uid += 1,
            1 => bad.caller.user_id = 1,
            2 => bad.caller.package_name = "foreign.package",
            3 => bad.caller.signer_sha256[0] ^= 1,
            4 => bad.caller.shared_uid = true,
            _ => bad.environment.active_user_id = 1,
        }
        let mut machine = StageMachine::new();
        assert_eq!(machine.stage(&spec, &borrowed, &bad), Err(Refusal::Revoked));
        assert_eq!(machine.pending_key(), None);
        assert_eq!(machine.active_key(), None);
    }
    for case in 0..3 {
        let mut wrong = spec.lease;
        match case {
            0 => wrong.generation += 1,
            1 => wrong.uid += 1,
            _ => wrong.user_id = 1,
        }
        let borrowed = borrowed_wms_lease(&pin, &wrong);
        assert_eq!(
            StageMachine::new().stage(&spec, &borrowed, &live()),
            Err(Refusal::Revoked)
        );
    }
}

#[test]
fn borrowed_authority_view_refuses_missing_changed_and_foreign_topology() {
    let pin = IdentityCheck::new("android.externaldesktop.authenticated", [0xab; 32]).unwrap();
    let spec = stage(&REPLICAS, &BINDINGS);
    let good = borrowed_wms_lease(&pin, &spec.lease);
    let mut foreign = DISPLAYS;
    foreign[1].token += 1;
    for topology in [
        None,
        Some(Topology {
            revision: 3,
            ..CURRENT.topology
        }),
        Some(Topology {
            displays: &DISPLAYS[..1],
            ..CURRENT.topology
        }),
        Some(Topology {
            displays: &foreign,
            ..CURRENT.topology
        }),
    ] {
        let bad = BorrowedWmsLease { topology, ..good };
        let mut machine = StageMachine::new();
        assert_eq!(machine.stage(&spec, &bad, &live()), Err(Refusal::Revoked));
        assert_eq!(machine.pending_key(), None);
        machine.stage(&spec, &good, &live()).unwrap();
        assert_eq!(machine.reconcile(&bad, &live()), Err(Refusal::Revoked));
        assert_eq!(machine.stage(&spec, &good, &live()), Err(Refusal::Revoked));
        assert_eq!(machine.phase(), Phase::Revoked);
    }
}

#[test]
fn borrowed_authority_expiry_retirement_and_clock_loss_stay_terminal() {
    let pin = IdentityCheck::new("android.externaldesktop.authenticated", [0xab; 32]).unwrap();
    let spec = stage(&REPLICAS, &BINDINGS);
    let good = borrowed_wms_lease(&pin, &spec.lease);
    for case in 0..3 {
        let mut machine = StageMachine::new();
        machine.stage(&spec, &good, &live()).unwrap();
        let mut bad = good;
        let mut sample = live();
        match case {
            0 => {
                bad.expires = 150;
                sample.now = 149;
                assert_eq!(machine.reconcile(&bad, &sample), Ok(()));
                sample.now = 150;
            }
            1 => bad.token_current = false,
            _ => sample.now = 99,
        }
        assert_eq!(machine.reconcile(&bad, &sample), Err(Refusal::Revoked));
        assert_eq!(machine.phase(), Phase::Revoked);
        assert_eq!(machine.active_key(), None);
        assert_eq!(machine.pending_key(), None);
        assert_eq!(machine.stage(&spec, &good, &live()), Err(Refusal::Revoked));
        assert_eq!(
            machine.route(&windows(KEY, false)[0].identity, &good, &live()),
            Route::AdmittedBlocked
        );
    }
}

#[test]
fn complete_two_phase_join_keeps_shared_channels_distinct() {
    let auth = authority();
    let spec = stage(&REPLICAS, &BINDINGS);
    let dropped_rows = windows(KEY, true);
    let enabled_rows = windows(KEY, false);
    let dropped = batch(&dropped_rows, 1);
    let enabled = batch(&enabled_rows, 2);
    let mut machine = StageMachine::new();
    assert_eq!(machine.stage_fixture(&spec, &auth, &live()), Ok(()));
    assert_eq!(machine.phase(), Phase::PendingDropAll);
    assert_eq!(
        machine.route(&enabled_rows[0].identity, &auth, &live()),
        Route::AdmittedBlocked
    );
    assert_eq!(
        machine.observe_fixture(KEY, &dropped, &auth, &live()),
        Ok(Transition::EnableOwnedDrop(KEY))
    );
    assert_eq!(machine.phase(), Phase::PendingEnabled);
    assert_eq!(
        machine.route(&enabled_rows[0].identity, &auth, &live()),
        Route::AdmittedBlocked
    );
    assert_eq!(
        machine.observe_fixture(KEY, &enabled, &auth, &live()),
        Ok(Transition::Activated(KEY))
    );
    assert_eq!(machine.phase(), Phase::Active);
    for row in &enabled_rows {
        assert_eq!(
            machine.route(&row.identity, &auth, &live()),
            Route::AdmittedValid
        );
    }
    let mut wrong = enabled_rows[0].identity;
    wrong.channel_key += 1;
    assert_eq!(
        machine.route(&wrong, &auth, &live()),
        Route::AdmittedBlocked
    );
    // Same channel/client tokens alone never claim an ordinary source window.
    wrong.tag = None;
    wrong.lineage = None;
    wrong.channel_key = enabled_rows[0].identity.channel_key;
    wrong.window_id = 900;
    wrong.window_lifetime_key = 10900;
    assert_eq!(
        machine.route(&wrong, &auth, &live()),
        Route::OrdinaryUnclaimed
    );
}

#[test]
fn both_endpoint_incarnations_are_fresh_and_loss_retires_generation() {
    for endpoint in 0..2 {
        let auth = authority();
        let spec = stage(&REPLICAS, &BINDINGS);
        let mut machine = StageMachine::new();
        machine.stage_fixture(&spec, &auth, &live()).unwrap();
        let mut changed = OUTPUTS;
        changed[endpoint].incarnation += 1;
        let current = Live {
            outputs: &changed,
            ..live()
        };
        assert_eq!(machine.reconcile(&auth, &current), Err(Refusal::Revoked));
        assert_eq!(machine.phase(), Phase::Revoked);
        assert_eq!(
            machine.stage_fixture(&spec, &auth, &live()),
            Err(Refusal::Revoked)
        );
        let mut revoked = windows(KEY, false)[0].identity;
        revoked.tag = None;
        assert_eq!(
            machine.route(&revoked, &auth, &live()),
            Route::AdmittedBlocked
        );
    }
    let mut replicas = REPLICAS;
    replicas[0].source.incarnation += 1;
    assert_eq!(
        StageMachine::new().stage_fixture(&stage(&replicas, &BINDINGS), &authority(), &live()),
        Err(Refusal::Foreign)
    );
    replicas = REPLICAS;
    replicas[0].destination.incarnation += 1;
    assert_eq!(
        StageMachine::new().stage_fixture(&stage(&replicas, &BINDINGS), &authority(), &live()),
        Err(Refusal::Foreign)
    );
}

#[test]
fn expiry_owner_and_protected_ui_refuse_without_phone_fallback() {
    for case in 0..6 {
        let auth = authority();
        let spec = stage(&REPLICAS, &BINDINGS);
        let mut machine = StageMachine::new();
        machine.stage_fixture(&spec, &auth, &live()).unwrap();
        let mut current = live();
        match case {
            0 => current.now = spec.expires_at,
            1 => current.environment.locked = true,
            2 => current.environment.active_user_id = 1,
            3 => current.caller.uid += 1,
            4 => current.caller.signer_sha256 = [0xcd; 32],
            _ => current.environment.user_enabled = false,
        }
        assert_eq!(
            machine.route(&windows(KEY, false)[0].identity, &auth, &current),
            Route::AdmittedBlocked
        );
        assert_eq!(machine.phase(), Phase::Revoked);
    }
    let mut spec = stage(&REPLICAS, &BINDINGS);
    spec.expires_at = i64::MAX;
    let auth = authority();
    let mut machine = StageMachine::new();
    machine.stage_fixture(&spec, &auth, &live()).unwrap();
    let expired_authority = Live {
        now: 5100,
        ..live()
    };
    assert_eq!(
        machine.reconcile(&auth, &expired_authority),
        Err(Refusal::Revoked)
    );
    let backwards = Live { now: -1, ..live() };
    assert_eq!(
        StageMachine::new().stage_fixture(&spec, &auth, &backwards),
        Err(Refusal::Revoked)
    );
}

#[test]
fn geometry_or_child_change_blocks_without_revoking_authority() {
    let auth = authority();
    let spec = stage(&REPLICAS, &BINDINGS);
    let drop_rows = windows(KEY, true);
    let enabled_rows = windows(KEY, false);
    let dropped = batch(&drop_rows, 1);
    let enabled = batch(&enabled_rows, 2);
    let mut machine = StageMachine::new();
    activate(&mut machine, &spec, &dropped, &enabled, &auth);
    let mut rotated = OUTPUTS;
    rotated[1].rotation = 1;
    let changed = Live {
        outputs: &rotated,
        ..live()
    };
    assert_eq!(
        machine.reconcile(&auth, &changed),
        Err(Refusal::GeometryChanged)
    );
    assert_eq!(machine.phase(), Phase::ActiveBlocked);
    assert_eq!(machine.active_key(), Some(KEY));
    assert_eq!(
        machine.route(&enabled_rows[0].identity, &auth, &changed),
        Route::AdmittedBlocked
    );
    let changed = Live {
        children: &CHILDREN[..1],
        ..live()
    };
    assert_eq!(
        machine.reconcile(&auth, &changed),
        Err(Refusal::GeometryChanged)
    );
    assert!(auth.owns(&caller(), 42, 100));
    assert_eq!(
        machine.route(&enabled_rows[0].identity, &auth, &live()),
        Route::AdmittedBlocked
    );
    let refreshed = batch(&enabled_rows, 3);
    assert_eq!(
        machine.observe_fixture(KEY, &refreshed, &auth, &live()),
        Ok(Transition::Refreshed(KEY))
    );
    assert_eq!(
        machine.route(&enabled_rows[0].identity, &auth, &live_report(3)),
        Route::AdmittedValid
    );
}

#[test]
fn coalesced_missing_partial_and_late_batches_never_skip_drop_join() {
    let auth = authority();
    let spec = stage(&REPLICAS, &BINDINGS);
    let drop_rows = windows(KEY, true);
    let enabled_rows = windows(KEY, false);
    let enabled_first = batch(&enabled_rows, 1);
    let missing = batch(&drop_rows[..1], 2);
    let mut partial = batch(&drop_rows, 3);
    partial.complete = false;
    let dropped = batch(&drop_rows, 4);
    let enabled = batch(&enabled_rows, 10); // Missing callback numbers are not invented proofs.
    let mut machine = StageMachine::new();
    machine.stage_fixture(&spec, &auth, &live()).unwrap();
    assert_eq!(
        machine.observe_fixture(KEY, &enabled_first, &auth, &live()),
        Err(Refusal::NotDropped)
    );
    assert_eq!(
        machine.observe_fixture(KEY, &missing, &auth, &live()),
        Err(Refusal::Incomplete)
    );
    assert_eq!(
        machine.observe_fixture(KEY, &partial, &auth, &live()),
        Err(Refusal::Incomplete)
    );
    assert_eq!(machine.phase(), Phase::PendingDropAll);
    assert_eq!(
        machine.observe_fixture(KEY, &dropped, &auth, &live()),
        Ok(Transition::EnableOwnedDrop(KEY))
    );
    assert_eq!(
        machine.observe_fixture(KEY, &dropped, &auth, &live()),
        Err(Refusal::Stale)
    );
    assert_eq!(
        machine.observe_fixture(KEY, &enabled, &auth, &live()),
        Ok(Transition::Activated(KEY))
    );
}

#[test]
fn callback_epoch_time_and_sequence_are_exact() {
    let auth = authority();
    let spec = stage(&REPLICAS, &BINDINGS);
    let rows = windows(KEY, true);
    for case in 0..5 {
        let mut observed = batch(&rows, 1);
        let mut key = KEY;
        match case {
            0 => key.epoch += 1,
            1 => key.geometry_revision += 1,
            2 => observed.observed_at = 99,
            3 => observed.observed_at = 101,
            _ => observed.sequence = 0,
        }
        let mut machine = StageMachine::new();
        machine.stage_fixture(&spec, &auth, &live()).unwrap();
        assert_eq!(
            machine.observe_fixture(key, &observed, &auth, &live()),
            Err(Refusal::Stale)
        );
        assert_eq!(machine.active_key(), None);
    }
}

#[test]
fn foreign_lineage_tags_geometry_and_stock_are_rejected() {
    let auth = authority();
    let spec = stage(&REPLICAS, &BINDINGS);
    for case in 0..12 {
        let mut rows = windows(KEY, true);
        let row = &mut rows[0];
        match case {
            0 => row.identity.lineage.as_mut().unwrap().source_layer_id = 999,
            1 => row.identity.lineage.as_mut().unwrap().mirror_roots = &[14, 3],
            2 => row.identity.lineage.as_mut().unwrap().mirror_roots = &[3],
            3 => row.identity.tag.as_mut().unwrap().stage.epoch += 1,
            4 => row.identity.tag = None,
            5 => row.identity.lineage = None,
            6 => row.identity.destination.incarnation += 1,
            7 => row.identity.client_window_key += 1,
            8 => row.transform.0[4] += 1.0,
            9 => row.crop.right -= 1,
            10 => row.stock.input_config = 0,
            _ => row.stock.drop_mode = 1,
        }
        let observed = batch(&rows, 1);
        let mut machine = StageMachine::new();
        machine.stage_fixture(&spec, &auth, &live()).unwrap();
        assert_eq!(
            machine.observe_fixture(KEY, &observed, &auth, &live()),
            Err(Refusal::Foreign),
            "case {case}"
        );
        assert_eq!(machine.phase(), Phase::PendingDropAll);
    }
}

#[test]
fn ambiguous_shared_channel_or_duplicate_observed_id_is_not_deduplicated() {
    let auth = authority();
    let spec = stage(&REPLICAS, &BINDINGS);
    for same_id in [false, true] {
        let mut rows = windows(KEY, true).to_vec();
        let mut duplicate = rows[0];
        let mut claims = CLAIMS.to_vec();
        if !same_id {
            duplicate.identity.window_id = 503;
            duplicate.identity.window_lifetime_key = 10503;
            claims.push(Claim {
                key: 4,
                authority_generation: 42,
                kind: ClaimKind::Window(WindowClaim {
                    lifetime_key: 10503,
                    window_id: 503,
                    source_layer_id: 111,
                    channel_key: 9,
                    client_window_key: 10,
                    destination: DESTINATION,
                    root_claim_key: 1,
                }),
            });
        }
        let registry = ClaimRegistry {
            revision: 2,
            rows: &claims,
            releases: &[],
        };
        rows.push(duplicate);
        let observed = batch(&rows, 1);
        let mut machine = StageMachine::new();
        machine.stage_fixture(&spec, &auth, &live()).unwrap();
        assert_eq!(
            machine.observe_fixture(
                KEY,
                &observed,
                &auth,
                &Live {
                    claims: &registry,
                    ..live()
                }
            ),
            Err(Refusal::Ambiguous)
        );
    }
}

#[test]
fn recreated_actual_window_id_requires_a_fresh_drop_join() {
    let auth = authority();
    let spec = stage(&REPLICAS, &BINDINGS);
    let drop_rows = windows(KEY, true);
    let mut enabled_rows = windows(KEY, false);
    enabled_rows[0].identity.window_id = 700;
    enabled_rows[0].identity.window_lifetime_key = 10700;
    let mut claims = CLAIMS.to_vec();
    claims.push(Claim {
        key: 4,
        authority_generation: 42,
        kind: ClaimKind::Window(WindowClaim {
            lifetime_key: 10700,
            window_id: 700,
            source_layer_id: 111,
            channel_key: 9,
            client_window_key: 10,
            destination: DESTINATION,
            root_claim_key: 1,
        }),
    });
    let registry = ClaimRegistry {
        revision: 2,
        rows: &claims,
        releases: &[],
    };
    let dropped = batch(&drop_rows, 1);
    let enabled = batch(&enabled_rows, 2);
    let mut machine = StageMachine::new();
    machine.stage_fixture(&spec, &auth, &live()).unwrap();
    machine
        .observe_fixture(KEY, &dropped, &auth, &live())
        .unwrap();
    assert_eq!(
        machine.observe_fixture(
            KEY,
            &enabled,
            &auth,
            &Live {
                claims: &registry,
                ..live()
            }
        ),
        Err(Refusal::Recreated)
    );
    assert_eq!(machine.phase(), Phase::PendingEnabled);
    assert_eq!(
        machine.route(&enabled_rows[0].identity, &auth, &live()),
        Route::AdmittedBlocked
    );
}

#[test]
fn conservative_non_candidate_remains_owned_without_gaining_dispatch_permission() {
    let auth = authority();
    let mut bindings = BINDINGS;
    for binding in &mut bindings {
        binding.stock.receiver_candidate = false;
    }
    let spec = stage(&REPLICAS, &bindings);
    let mut dropped_rows = windows(KEY, true);
    let mut enabled_rows = windows(KEY, false);
    for row in dropped_rows.iter_mut().chain(enabled_rows.iter_mut()) {
        row.stock.receiver_candidate = false;
    }
    let dropped = batch(&dropped_rows, 1);
    let enabled = batch(&enabled_rows, 2);
    let mut machine = StageMachine::new();
    activate(&mut machine, &spec, &dropped, &enabled, &auth);
    // A conservative exclusion does not erase the genuine retained receiver
    // identities or turn their rows into ordinary Android dispatch targets.
    for row in &enabled_rows {
        assert_eq!(machine.route(&row.identity, &auth, &live()), Route::AdmittedBlocked);
    }
}

#[test]
fn enabled_batch_cannot_clear_stock_drop_or_security() {
    let auth = authority();
    let mut bindings = BINDINGS;
    for binding in &mut bindings {
        binding.stock = StockState {
            input_config: 0xf0f0,
            drop_mode: 2,
            receiver_candidate: false,
        };
    }
    let spec = stage(&REPLICAS, &bindings);
    let mut drop_rows = windows(KEY, true);
    let mut enabled_rows = windows(KEY, false);
    for row in drop_rows.iter_mut().chain(enabled_rows.iter_mut()) {
        row.stock = bindings[0].stock
    }
    let dropped = batch(&drop_rows, 1);
    let enabled = batch(&enabled_rows, 2);
    let mut machine = StageMachine::new();
    activate(&mut machine, &spec, &dropped, &enabled, &auth);
    assert_eq!(
        machine.route(&enabled_rows[0].identity, &auth, &live()),
        Route::AdmittedBlocked
    );
    let mut cleared = enabled_rows;
    cleared[0].stock = STOCK;
    let changed = batch(&cleared, 2);
    let mut machine = StageMachine::new();
    machine.stage_fixture(&spec, &auth, &live()).unwrap();
    machine
        .observe_fixture(KEY, &dropped, &auth, &live())
        .unwrap();
    assert_eq!(
        machine.observe_fixture(KEY, &changed, &auth, &live()),
        Err(Refusal::Foreign)
    );
    let still_dropped = batch(&drop_rows, 3);
    assert_eq!(
        machine.observe_fixture(KEY, &still_dropped, &auth, &live()),
        Err(Refusal::NotEnabled)
    );
}

#[test]
fn replacement_is_latest_wins_but_invalid_requests_preserve_active() {
    let auth = authority();
    let spec = stage(&REPLICAS, &BINDINGS);
    let dropped_rows = windows(KEY, true);
    let enabled_rows = windows(KEY, false);
    let dropped = batch(&dropped_rows, 1);
    let enabled = batch(&enabled_rows, 2);
    let mut next = stage(&REPLICAS, &BINDINGS);
    next.key = StageKey {
        geometry_revision: 11,
        epoch: 2,
        ..KEY
    };
    let mut latest = stage(&REPLICAS, &BINDINGS);
    latest.key = StageKey {
        geometry_revision: 12,
        epoch: 3,
        ..KEY
    };
    let latest_drop_rows = windows(latest.key, true);
    let latest_enabled_rows = windows(latest.key, false);
    let latest_drop = batch(&latest_drop_rows, 3);
    let latest_enabled = batch(&latest_enabled_rows, 4);
    let mut invalid = stage(&REPLICAS, &BINDINGS[..1]);
    invalid.key = next.key;
    let mut machine = StageMachine::new();
    activate(&mut machine, &spec, &dropped, &enabled, &auth);
    assert_eq!(
        machine.stage_fixture(&invalid, &auth, &live()),
        Err(Refusal::Incomplete)
    );
    assert_eq!(
        machine.route(&enabled_rows[0].identity, &auth, &live()),
        Route::AdmittedValid
    );
    machine.stage_fixture(&next, &auth, &live()).unwrap();
    assert_eq!(machine.active_key(), Some(KEY));
    assert_eq!(
        machine.route(&enabled_rows[0].identity, &auth, &live()),
        Route::AdmittedBlocked
    );
    machine.stage_fixture(&latest, &auth, &live()).unwrap();
    assert_eq!(
        machine.observe_fixture(next.key, &dropped, &auth, &live()),
        Err(Refusal::Stale)
    );
    machine
        .observe_fixture(latest.key, &latest_drop, &auth, &live())
        .unwrap();
    machine
        .observe_fixture(latest.key, &latest_enabled, &auth, &live())
        .unwrap();
    assert_eq!(machine.active_key(), Some(latest.key));
    assert_eq!(
        machine.active_key().unwrap().authority_generation,
        KEY.authority_generation
    );
    assert_eq!(
        machine.active_key().unwrap().atlas_revision,
        KEY.atlas_revision
    );
    assert_eq!(
        machine.route(&enabled_rows[0].identity, &auth, &live()),
        Route::AdmittedBlocked
    );
}

#[test]
fn explicit_revoke_is_generation_exact_terminal_and_never_phone_fallback() {
    let auth = authority();
    let spec = stage(&REPLICAS, &BINDINGS);
    let rows = windows(KEY, true);
    let observed = batch(&rows, 1);
    let mut machine = StageMachine::new();
    machine.stage_fixture(&spec, &auth, &live()).unwrap();
    assert!(!machine.revoke(41));
    assert_eq!(machine.phase(), Phase::PendingDropAll);
    assert!(machine.revoke(42));
    assert_eq!(machine.phase(), Phase::Revoked);
    assert_eq!(
        machine.observe_fixture(KEY, &observed, &auth, &live()),
        Err(Refusal::Stale)
    );
    assert_eq!(
        machine.stage_fixture(&spec, &auth, &live()),
        Err(Refusal::Revoked)
    );
    assert_eq!(
        machine.route(&rows[0].identity, &auth, &live()),
        Route::AdmittedBlocked
    );
}

#[test]
fn no_extras_successor_clears_only_after_old_tagged_rows_are_actually_absent() {
    let auth = authority();
    let spec = stage(&REPLICAS, &BINDINGS);
    let dropped_rows = windows(KEY, true);
    let enabled_rows = windows(KEY, false);
    let dropped = batch(&dropped_rows, 1);
    let enabled = batch(&enabled_rows, 2);
    let placements = [Placement {
        bounds: rect(10, 10, 410, 310),
        ..PLACEMENTS[0]
    }];
    let desired = Frame {
        placements: &placements,
        ..DESIRED
    };
    let clear = Stage {
        key: StageKey {
            epoch: 2,
            geometry_revision: 11,
            ..KEY
        },
        desired: &desired,
        ..stage(&[], &[])
    };
    let stale_old = batch(&enabled_rows, 3);
    let absent_drop = batch(&[], 4);
    let absent_enabled = batch(&[], 5);
    let cleared_tasks = [Task {
        bounds: placements[0].bounds,
        ..TASKS[0]
    }];
    let cleared_snapshot = Snapshot {
        tasks: &cleared_tasks,
        revision: 10,
        ..CURRENT
    };
    let committed_clear = Live {
        snapshot: &cleared_snapshot,
        ..live()
    };
    let mut machine = StageMachine::new();
    activate(&mut machine, &spec, &dropped, &enabled, &auth);
    machine.stage_fixture(&clear, &auth, &live()).unwrap();
    assert_eq!(
        machine.observe_fixture(clear.key, &stale_old, &auth, &committed_clear),
        Err(Refusal::Foreign)
    );
    machine
        .observe_fixture(clear.key, &absent_drop, &auth, &committed_clear)
        .unwrap();
    machine
        .observe_fixture(clear.key, &absent_enabled, &auth, &committed_clear)
        .unwrap();
    assert_eq!(machine.active_key(), Some(clear.key));
    assert_eq!(
        machine.route(&enabled_rows[0].identity, &auth, &live()),
        Route::AdmittedBlocked
    );
}

#[test]
fn limits_are_frozen_and_bound_children_bindings_regions_and_observed_rows() {
    assert_eq!(
        (
            MAX_CHILDREN_PER_TASK,
            MAX_BINDINGS,
            MAX_RECTS_PER_WINDOW,
            MAX_RECTS,
            MAX_MIRROR_ROOTS
        ),
        (256, 8192, 1024, 32768, 50)
    );
    let auth = authority();
    let children: Vec<_> = (0..257)
        .map(|i| Child {
            child_key: 1000 + i,
            source_layer_id: 1000 + i as u32,
            ..CHILDREN[0]
        })
        .collect();
    let bindings: Vec<_> = children.iter().map(|c| binding(c.child_key)).collect();
    let spec = stage(&REPLICAS, &bindings[..256]);
    let accepted = Live {
        children: &children[..256],
        ..live()
    };
    assert_eq!(
        StageMachine::new().stage_fixture(&spec, &auth, &accepted),
        Ok(())
    );
    let spec = stage(&REPLICAS, &bindings);
    let overflow = Live {
        children: &children,
        ..live()
    };
    assert_eq!(
        StageMachine::new().stage_fixture(&spec, &auth, &overflow),
        Err(Refusal::Overflow)
    );
    let too_many = vec![BINDINGS[0]; MAX_BINDINGS + 1];
    assert_eq!(
        StageMachine::new().stage_fixture(&stage(&REPLICAS, &too_many), &auth, &live()),
        Err(Refusal::Overflow)
    );
    let too_many = vec![CHILDREN[0]; MAX_BINDINGS + 1];
    let overflow = Live {
        children: &too_many,
        ..live()
    };
    assert_eq!(
        StageMachine::new().stage_fixture(&stage(&REPLICAS, &BINDINGS), &auth, &overflow),
        Err(Refusal::Overflow)
    );
    let spec = stage(&REPLICAS, &BINDINGS);
    let too_many = vec![windows(KEY, true)[0]; MAX_BINDINGS + 1];
    let observed = batch(&too_many, 1);
    let mut machine = StageMachine::new();
    machine.stage_fixture(&spec, &auth, &live()).unwrap();
    assert_eq!(
        machine.observe_fixture(KEY, &observed, &auth, &live()),
        Err(Refusal::Overflow)
    );
}

#[test]
fn region_complexity_is_counted_before_traversal_and_not_silently_truncated() {
    let auth = authority();
    let region = vec![REGION[0]; MAX_RECTS_PER_WINDOW + 1];
    let bindings = [
        Binding {
            region: &region,
            ..BINDINGS[0]
        },
        BINDINGS[1],
    ];
    assert_eq!(
        StageMachine::new().stage_fixture(&stage(&REPLICAS, &bindings), &auth, &live()),
        Err(Refusal::Overflow)
    );
    let region = vec![REGION[0]; MAX_RECTS_PER_WINDOW];
    let children: Vec<_> = (0..33)
        .map(|i| Child {
            child_key: 1000 + i,
            source_layer_id: 1000 + i as u32,
            ..CHILDREN[0]
        })
        .collect();
    let bindings: Vec<_> = children
        .iter()
        .map(|c| Binding {
            child_key: c.child_key,
            region: &region,
            ..BINDINGS[0]
        })
        .collect();
    let context = Live {
        children: &children,
        ..live()
    };
    assert_eq!(
        StageMachine::new().stage_fixture(&stage(&REPLICAS, &bindings), &auth, &context),
        Err(Refusal::Overflow)
    );
}

#[test]
fn full_fifty_root_lineage_is_preserved_and_fifty_one_or_repeated_root_refused() {
    let auth = authority();
    let roots: Vec<_> = (0..50).map(|i| 0x80000000 + i).collect();
    let replicas = [Replica {
        mirror_roots: &roots,
        ..REPLICAS[0]
    }];
    let spec = stage(&replicas, &BINDINGS);
    let mut claims = CLAIMS;
    claims[0].kind = ClaimKind::Root(RootClaim {
        lifetime_key: 10000,
        owned_root_id: roots[49],
        source: SOURCE,
        destination: DESTINATION,
        mirror_roots: &roots,
    });
    let registry = ClaimRegistry {
        revision: 1,
        rows: &claims,
        releases: &[],
    };
    let context = Live {
        claims: &registry,
        ..live()
    };
    let mut rows = windows(KEY, true);
    for row in &mut rows {
        row.identity.lineage.as_mut().unwrap().mirror_roots = &roots
    }
    let observed = batch(&rows, 1);
    let mut machine = StageMachine::new();
    machine.stage_fixture(&spec, &auth, &context).unwrap();
    assert_eq!(
        machine.observe_fixture(KEY, &observed, &auth, &context),
        Ok(Transition::EnableOwnedDrop(KEY))
    );
    for roots in [vec![3; 51], vec![3, 14, 3], vec![], vec![u32::MAX]] {
        let replicas = [Replica {
            mirror_roots: &roots,
            ..REPLICAS[0]
        }];
        assert_eq!(
            StageMachine::new().stage_fixture(&stage(&replicas, &BINDINGS), &auth, &live()),
            Err(Refusal::Foreign)
        );
    }
}

#[test]
fn duplicate_tables_invalid_transforms_crops_regions_and_rotations_refuse() {
    let auth = authority();
    let duplicates = [BINDINGS[0], BINDINGS[0]];
    assert_eq!(
        StageMachine::new().stage_fixture(&stage(&REPLICAS, &duplicates), &auth, &live()),
        Err(Refusal::Invalid)
    );
    let children = [CHILDREN[0], CHILDREN[0]];
    assert_eq!(
        StageMachine::new().stage_fixture(
            &stage(&REPLICAS, &BINDINGS),
            &auth,
            &Live {
                children: &children,
                ..live()
            }
        ),
        Err(Refusal::Invalid)
    );
    for transform in [
        Transform([f32::NAN; 6]),
        Transform([f32::INFINITY; 6]),
        Transform([1.0, 1.0, 1.0, 1.0, 0.0, 0.0]),
    ] {
        let bindings = [
            Binding {
                transform,
                ..BINDINGS[0]
            },
            BINDINGS[1],
        ];
        assert_eq!(
            StageMachine::new().stage_fixture(&stage(&REPLICAS, &bindings), &auth, &live()),
            Err(Refusal::Invalid)
        );
    }
    for crop in [
        rect(-1, 100, 64, 400),
        rect(0, 100, i32::MAX, 400),
        rect(0, 100, 0, 400),
    ] {
        let bindings = [
            Binding {
                crop,
                ..BINDINGS[0]
            },
            BINDINGS[1],
        ];
        assert_eq!(
            StageMachine::new().stage_fixture(&stage(&REPLICAS, &bindings), &auth, &live()),
            Err(Refusal::Invalid)
        );
    }
    let duplicate_region = [REGION[0]; 2];
    let bindings = [
        Binding {
            region: &duplicate_region,
            ..BINDINGS[0]
        },
        BINDINGS[1],
    ];
    assert_eq!(
        StageMachine::new().stage_fixture(&stage(&REPLICAS, &bindings), &auth, &live()),
        Err(Refusal::Invalid)
    );
    let mut outputs = OUTPUTS;
    outputs[0].rotation = 4;
    assert_eq!(
        StageMachine::new().stage_fixture(
            &stage(&REPLICAS, &BINDINGS),
            &auth,
            &Live {
                outputs: &outputs,
                ..live()
            }
        ),
        Err(Refusal::Revoked)
    );
}

#[test]
fn explicit_pixel_seams_are_validated_not_inferred_or_overlapped() {
    let auth = authority();
    for seams in [&[][..], &SEAMS[..]] {
        let spec = Stage {
            seams,
            ..stage(&REPLICAS, &BINDINGS)
        };
        assert_eq!(
            StageMachine::new().stage_fixture(&spec, &auth, &live()),
            Ok(())
        );
    }
    for seam in [
        Seam {
            end: 721,
            ..SEAMS[0]
        },
        Seam {
            edge: Edge::Left,
            ..SEAMS[0]
        },
        Seam {
            start: i32::MIN,
            end: i32::MAX,
            ..SEAMS[0]
        },
        Seam {
            source: DESTINATION,
            ..SEAMS[0]
        },
    ] {
        let seams = [seam];
        let spec = Stage {
            seams: &seams,
            ..stage(&REPLICAS, &BINDINGS)
        };
        assert_eq!(
            StageMachine::new().stage_fixture(&spec, &auth, &live()),
            Err(Refusal::Invalid)
        );
    }
    let seams = [SEAMS[0], SEAMS[0]];
    assert_eq!(
        StageMachine::new().stage_fixture(
            &Stage {
                seams: &seams,
                ..stage(&REPLICAS, &BINDINGS)
            },
            &auth,
            &live()
        ),
        Err(Refusal::Invalid)
    );
}

#[test]
fn exhausted_epoch_and_stale_revisions_do_not_wrap_or_replace_success() {
    let auth = authority();
    let mut spec = stage(&REPLICAS, &BINDINGS);
    spec.key.epoch = i64::MAX;
    let mut machine = StageMachine::new();
    machine.stage_fixture(&spec, &auth, &live()).unwrap();
    let stale = stage(&REPLICAS, &BINDINGS);
    assert_eq!(
        machine.stage_fixture(&stale, &auth, &live()),
        Err(Refusal::Stale)
    );
    assert_eq!(
        machine.stage_fixture(&spec, &auth, &live()),
        Err(Refusal::Stale)
    );
    assert_eq!(machine.pending_key(), Some(spec.key));
    let mut spec = stage(&REPLICAS, &BINDINGS);
    spec.key.geometry_revision = CURRENT.revision - 1;
    assert_eq!(
        StageMachine::new().stage_fixture(&spec, &auth, &live()),
        Err(Refusal::Stale)
    );
}

#[test]
fn newer_incomplete_callback_fences_older_exact_activation_and_active_readback() {
    let auth = authority();
    let spec = stage(&REPLICAS, &BINDINGS);
    let dropped_rows = windows(KEY, true);
    let enabled_rows = windows(KEY, false);
    let dropped = batch(&dropped_rows, 1);
    let late = batch(&enabled_rows, 2);
    let incomplete = batch(&enabled_rows[..1], 3);
    let fresh = batch(&enabled_rows, 4);
    let missing_active = batch(&enabled_rows[..1], 5);
    let refreshed = batch(&enabled_rows, 6);
    let mut machine = StageMachine::new();
    machine.stage_fixture(&spec, &auth, &live()).unwrap();
    machine
        .observe_fixture(KEY, &dropped, &auth, &live())
        .unwrap();
    assert_eq!(
        machine.observe_fixture(KEY, &incomplete, &auth, &live()),
        Err(Refusal::Incomplete)
    );
    assert_eq!(
        machine.observe_fixture(KEY, &late, &auth, &live()),
        Err(Refusal::Stale)
    );
    assert_eq!(machine.active_key(), None);
    assert_eq!(
        machine.observe_fixture(KEY, &fresh, &auth, &live()),
        Ok(Transition::Activated(KEY))
    );
    assert_eq!(
        machine.observe_fixture(KEY, &missing_active, &auth, &live()),
        Err(Refusal::Incomplete)
    );
    assert_eq!(machine.phase(), Phase::ActiveBlocked);
    assert_eq!(machine.active_key(), Some(KEY));
    assert_eq!(
        machine.route(&enabled_rows[0].identity, &auth, &live()),
        Route::AdmittedBlocked
    );
    assert_eq!(
        machine.observe_fixture(KEY, &fresh, &auth, &live()),
        Err(Refusal::Stale)
    );
    assert_eq!(
        machine.observe_fixture(KEY, &refreshed, &auth, &live()),
        Ok(Transition::Refreshed(KEY))
    );
    assert_eq!(
        machine.route(&enabled_rows[0].identity, &auth, &live_report(6)),
        Route::AdmittedValid
    );
}

#[test]
fn callbacks_during_geometry_mismatch_still_fence_older_exact_snapshots() {
    let auth = authority();
    let spec = stage(&REPLICAS, &BINDINGS);
    let dropped_rows = windows(KEY, true);
    let enabled_rows = windows(KEY, false);
    let dropped = batch(&dropped_rows, 1);
    let late = batch(&enabled_rows, 2);
    let newer = batch(&enabled_rows, 3);
    let fresh = batch(&enabled_rows, 4);
    let mut rotated = OUTPUTS;
    rotated[1].rotation = 1;
    let changed = Live {
        outputs: &rotated,
        ..live()
    };
    let mut machine = StageMachine::new();
    machine.stage_fixture(&spec, &auth, &live()).unwrap();
    machine
        .observe_fixture(KEY, &dropped, &auth, &live())
        .unwrap();
    assert_eq!(
        machine.observe_fixture(KEY, &newer, &auth, &changed),
        Err(Refusal::GeometryChanged)
    );
    assert_eq!(
        machine.observe_fixture(KEY, &late, &auth, &live()),
        Err(Refusal::Stale)
    );
    assert_eq!(machine.active_key(), None);
    assert_eq!(
        machine.observe_fixture(KEY, &fresh, &auth, &live()),
        Ok(Transition::Activated(KEY))
    );
}

// A small test-only immutable arena for three explicit generations; these are
// value fixtures, not OS handles. Allocation is confined to this std test crate.
fn empty_generation(
    generation: i64,
    epoch: i64,
) -> (Authority<'static>, Stage<'static>, Live<'static>) {
    let displays = Box::leak(Box::new(DISPLAYS.map(|d| Display {
        shell_generation: generation,
        ..d
    })));
    let placements = Box::leak(Box::new([Placement {
        bounds: rect(10, 10, 410, 310),
        ..PLACEMENTS[0]
    }]));
    let tasks = Box::leak(Box::new([Task {
        bounds: placements[0].bounds,
        ..TASKS[0]
    }]));
    let snapshot = Box::leak(Box::new(Snapshot {
        generation,
        revision: 9,
        topology: Topology {
            revision: 2,
            displays,
        },
        tasks,
    }));
    let desired = Box::leak(Box::new(Frame {
        generation,
        placements,
        ..DESIRED
    }));
    let outputs = Box::leak(Box::new([
        Output {
            display: displays[0],
            ..OUTPUTS[0]
        },
        Output {
            display: displays[1],
            ..OUTPUTS[1]
        },
    ]));
    let key = StageKey {
        authority_generation: generation,
        epoch,
        ..KEY
    };
    let native = Live {
        environment: Environment {
            topology: snapshot.topology,
            ..live().environment
        },
        outputs,
        snapshot,
        prepared: Some(PreparedGeometry {
            key,
            desired,
            origins: &ORIGINS,
            seams: &SEAMS,
        }),
        applied: Some(AppliedGeometry {
            key,
            reported_sequence: 1,
            origins: &ORIGINS,
            seams: &SEAMS,
            removal_committed_and_reported: true,
        }),
        ..live()
    };
    let mut auth = Authority::new("android.externaldesktop.authenticated", [0xab; 32], generation).unwrap();
    let lease = auth.open(&caller(), &native.environment, external_desktop_broker_core::API_VERSION, 100).unwrap();
    let spec = Stage {
        key,
        lease,
        current: snapshot,
        desired,
        ..stage(&[], &[])
    };
    (auth, spec, native)
}

#[test]
fn historical_untagged_roots_and_windows_survive_supersession_clear_and_multiple_revokes() {
    let auth = authority();
    let spec = stage(&REPLICAS, &BINDINGS);
    let superseder = Stage {
        key: StageKey { epoch: 2, ..KEY },
        ..stage(&REPLICAS, &BINDINGS)
    };
    let mut rows = windows(KEY, false);
    for row in &mut rows {
        row.identity.tag = None
    }
    let surviving = batch(&rows, 1);
    let mut machine = StageMachine::new();
    machine.stage_fixture(&spec, &auth, &live()).unwrap();
    machine.stage_fixture(&superseder, &auth, &live()).unwrap();
    assert_eq!(
        machine.observe_fixture(superseder.key, &surviving, &auth, &live()),
        Err(Refusal::Foreign)
    );
    assert!(machine.revoke(42));
    let (auth43, clear43, native43) = empty_generation(43, 3);
    machine.stage(&clear43, &auth43, &native43).unwrap();
    assert_eq!(
        machine.observe_fixture(clear43.key, &surviving, &auth43, &native43),
        Err(Refusal::Stale)
    );
    let surviving43 = batch(&rows, 2);
    assert_eq!(
        machine.observe_fixture(clear43.key, &surviving43, &auth43, &native43),
        Err(Refusal::Foreign)
    );
    assert!(machine.revoke(43));
    let (auth44, clear44, native44) = empty_generation(44, 4);
    machine.stage(&clear44, &auth44, &native44).unwrap();
    let surviving44 = batch(&rows, 3);
    assert_eq!(
        machine.observe_fixture(clear44.key, &surviving44, &auth44, &native44),
        Err(Refusal::Foreign)
    );
    assert!(machine.revoke(44));
    let mut known = rows[0].identity;
    known.lineage = None; // Known actual lifetime stays owned despite BOTH fields missing.
    assert_eq!(
        machine.route(&known, &auth44, &native44),
        Route::AdmittedBlocked
    );
    let original = WindowIdentity {
        window_id: 900,
        window_lifetime_key: 10900,
        ..known
    };
    assert_eq!(
        machine.route(&original, &auth44, &native44),
        Route::OrdinaryUnclaimed
    );
}

#[test]
fn retired_only_claim_cannot_gain_admission_from_unrelated_active_batch_membership() {
    let auth = authority();
    let spec = stage(&REPLICAS, &BINDINGS);
    let mut machine = StageMachine::new();
    machine.stage_fixture(&spec, &auth, &live()).unwrap();
    machine.revoke(42);
    let (auth43, clear, native) = empty_generation(43, 2);
    let mut row = window(CHILDREN[0], 777, clear.key, false);
    row.identity.tag = None;
    row.identity.lineage = Some(Lineage {
        source_layer_id: 111,
        mirror_roots: &[999],
    });
    let rows = [row];
    let drop = batch(&rows, 1);
    let enabled = batch(&rows, 2);
    machine.stage(&clear, &auth43, &native).unwrap();
    machine
        .observe_fixture(clear.key, &drop, &auth43, &native)
        .unwrap();
    machine
        .observe_fixture(clear.key, &enabled, &auth43, &native)
        .unwrap();
    let mut claims = CLAIMS.to_vec();
    claims.push(Claim {
        key: 4,
        authority_generation: 42,
        kind: ClaimKind::Root(RootClaim {
            lifetime_key: 20000,
            owned_root_id: 999,
            source: SOURCE,
            destination: DESTINATION,
            mirror_roots: &[999],
        }),
    });
    let registry = ClaimRegistry {
        revision: 2,
        rows: &claims,
        releases: &[],
    };
    let current = Live {
        claims: &registry,
        applied: Some(AppliedGeometry {
            reported_sequence: 2,
            ..native.applied.unwrap()
        }),
        ..native
    };
    assert_eq!(
        machine.route(&row.identity, &auth43, &current),
        Route::AdmittedBlocked
    );
}

#[test]
fn clear_refuses_surviving_untagged_root_and_known_lifetime_with_both_fields_removed() {
    let auth = authority();
    let spec = stage(&REPLICAS, &BINDINGS);
    let drop_rows = windows(KEY, true);
    let enabled_rows = windows(KEY, false);
    let dropped = batch(&drop_rows, 1);
    let enabled = batch(&enabled_rows, 2);
    let placements = [Placement {
        bounds: rect(10, 10, 410, 310),
        ..PLACEMENTS[0]
    }];
    let tasks = [Task {
        bounds: placements[0].bounds,
        ..TASKS[0]
    }];
    let actual = Snapshot {
        revision: 10,
        tasks: &tasks,
        ..CURRENT
    };
    let desired = Frame {
        placements: &placements,
        ..DESIRED
    };
    let clear = Stage {
        key: StageKey {
            epoch: 2,
            geometry_revision: 11,
            ..KEY
        },
        desired: &desired,
        ..stage(&[], &[])
    };
    let native = Live {
        snapshot: &actual,
        ..live()
    };
    for strip_lineage in [false, true] {
        let mut surviving_rows = enabled_rows;
        for row in &mut surviving_rows {
            row.identity.tag = None;
            if strip_lineage {
                row.identity.lineage = None
            }
        }
        let surviving = batch(&surviving_rows, 3);
        let mut machine = StageMachine::new();
        activate(&mut machine, &spec, &dropped, &enabled, &auth);
        machine.stage_fixture(&clear, &auth, &live()).unwrap();
        assert_eq!(
            machine.observe_fixture(clear.key, &surviving, &auth, &native),
            Err(Refusal::Foreign)
        );
        assert_eq!(machine.active_key(), Some(KEY));
        assert_eq!(
            machine.route(&surviving_rows[0].identity, &auth, &native),
            Route::AdmittedBlocked
        );
    }
}

#[test]
fn actual_geometry_is_independent_and_drop_callback_may_precede_applied_witness() {
    let auth = authority();
    let spec = stage(&REPLICAS, &BINDINGS);
    let rows = windows(KEY, true);
    let enabled_rows = windows(KEY, false);
    let dropped = batch(&rows, 1);
    let enabled = batch(&enabled_rows, 2);
    let before_tasks = [Task {
        bounds: rect(0, 0, 400, 300),
        ..TASKS[0]
    }];
    let before = Snapshot {
        tasks: &before_tasks,
        ..CURRENT
    };
    let prepared_stage = Stage {
        current: &before,
        ..spec
    };
    let prepared_native = Live {
        snapshot: &before,
        applied: None,
        ..live()
    };
    let mut machine = StageMachine::new();
    machine
        .stage(&prepared_stage, &auth, &prepared_native)
        .unwrap();
    assert_eq!(
        machine.observe(KEY, &dropped, &auth, &prepared_native),
        Err(Refusal::GeometryChanged)
    );
    assert_eq!(machine.active_key(), None);
    assert_eq!(
        machine.progress(&auth, &live_report(1)),
        Ok(Transition::EnableOwnedDrop(KEY))
    );
    assert_eq!(
        machine.progress(&auth, &live_report(1)),
        Err(Refusal::Stale)
    );
    assert_eq!(
        machine.observe(KEY, &enabled, &auth, &live_report(2)),
        Ok(Transition::Activated(KEY))
    );
    // Same outputs/children/authority, changed actual placement and revision.
    let moved_tasks = [Task {
        bounds: rect(901, 100, 1089, 400),
        ..TASKS[0]
    }];
    let moved = Snapshot {
        revision: 10,
        tasks: &moved_tasks,
        ..CURRENT
    };
    let changed_key = StageKey {
        geometry_revision: 11,
        epoch: 2,
        ..KEY
    };
    let changed = Live {
        snapshot: &moved,
        applied: Some(AppliedGeometry {
            key: changed_key,
            reported_sequence: 3,
            origins: &ORIGINS,
            seams: &SEAMS,
            removal_committed_and_reported: true,
        }),
        ..live()
    };
    assert_eq!(
        machine.route(&enabled_rows[0].identity, &auth, &changed),
        Route::AdmittedBlocked
    );
    assert_eq!(machine.phase(), Phase::ActiveBlocked);
    assert!(auth.owns(&caller(), 42, 100));
    // Replaying the old applied proof/body after observing the newer key is stale.
    assert_eq!(
        machine.route(&enabled_rows[0].identity, &auth, &live_report(2)),
        Route::AdmittedBlocked
    );
    assert_eq!(
        machine.progress(&auth, &live_report(2)),
        Err(Refusal::Stale)
    );
    let stale_base = Live {
        snapshot: &before,
        ..live()
    };
    assert_eq!(
        StageMachine::new().stage(&stage(&REPLICAS, &BINDINGS), &auth, &stale_base),
        Err(Refusal::GeometryChanged)
    );
}

#[test]
fn terminal_authority_loss_wins_over_invalid_claims_and_stays_terminal_after_restore() {
    let auth = authority();
    let spec = stage(&REPLICAS, &BINDINGS);
    let missing = ClaimRegistry {
        revision: 2,
        rows: &[],
        releases: &[],
    };
    for case in 0..3 {
        let mut outputs = OUTPUTS;
        outputs[1].incarnation += 1;
        let mut bad = Live {
            claims: &missing,
            ..live()
        };
        match case {
            0 => bad.environment.locked = true,
            1 => bad.now = 1000,
            _ => bad.outputs = &outputs,
        }
        let mut machine = StageMachine::new();
        machine.stage_fixture(&spec, &auth, &live()).unwrap();
        assert_eq!(machine.reconcile(&auth, &bad), Err(Refusal::Revoked));
        assert_eq!(
            machine.stage_fixture(&spec, &auth, &live()),
            Err(Refusal::Revoked)
        );
        let mut identity = windows(KEY, false)[0].identity;
        identity.tag = None;
        identity.lineage = None;
        assert_eq!(
            machine.route(&identity, &auth, &live()),
            Route::AdmittedBlocked
        );
    }
}

#[test]
fn ownership_removal_requires_exact_retirement_report_submission_and_tail_proofs() {
    let auth = authority();
    let spec = stage(&REPLICAS, &BINDINGS);
    let absent = batch(&[], 1);
    let proofs = CLAIMS.map(|claim| ReleaseProof {
        claim,
        object_retired: true,
        committed_removal_fence: 9,
        reported_sequence: 1,
        all_referencing_submissions_fenced: true,
        all_epoch_streams_queues_tails_drained: true,
    });
    for case in 0..7 {
        let mut changed = proofs;
        match case {
            0 => changed[0].object_retired = false,
            1 => changed[0].committed_removal_fence = 0,
            2 => changed[0].reported_sequence = 2,
            3 => changed[0].all_referencing_submissions_fenced = false,
            4 => changed[0].all_epoch_streams_queues_tails_drained = false,
            5 => changed[0].claim.authority_generation += 1,
            _ => {}
        }
        let registry = ClaimRegistry {
            revision: 2,
            rows: &[],
            releases: if case == 6 { &[] } else { &changed },
        };
        let current = Live {
            claims: &registry,
            ..live_report(1)
        };
        let mut machine = StageMachine::new();
        machine.stage_fixture(&spec, &auth, &live()).unwrap();
        assert_eq!(
            machine.observe_fixture(KEY, &absent, &auth, &live()),
            Err(Refusal::Incomplete)
        );
        assert_eq!(
            machine.reconcile(&auth, &current),
            Err(Refusal::ClaimsChanged)
        );
        let mut identity = windows(KEY, false)[0].identity;
        identity.tag = None;
        identity.lineage = None;
        assert_eq!(
            machine.route(&identity, &auth, &current),
            Route::AdmittedBlocked
        );
    }
    let registry = ClaimRegistry {
        revision: 2,
        rows: &[],
        releases: &proofs,
    };
    let mut machine = StageMachine::new();
    machine.stage_fixture(&spec, &auth, &live()).unwrap();
    assert_eq!(
        machine.observe_fixture(KEY, &absent, &auth, &live()),
        Err(Refusal::Incomplete)
    );
    // Atomic release of root AND dependent windows is accepted, but cannot
    // validate the old presentation. No input or lifetime destructor is run.
    assert_eq!(
        machine.reconcile(
            &auth,
            &Live {
                claims: &registry,
                ..live_report(1)
            }
        ),
        Err(Refusal::GeometryChanged)
    );
    let root_only_removed = ClaimRegistry {
        revision: 2,
        rows: &CLAIMS[1..],
        releases: &proofs[..1],
    };
    assert_eq!(
        StageMachine::new().stage_fixture(
            &spec,
            &auth,
            &Live {
                claims: &root_only_removed,
                ..live()
            }
        ),
        Err(Refusal::ClaimsChanged)
    );
}

#[test]
fn stable_lifetime_retagging_needs_no_object_death_and_ledger_overflow_backpressures() {
    let auth = authority();
    let spec = stage(&REPLICAS, &BINDINGS);
    let next = Stage {
        key: StageKey {
            epoch: 2,
            geometry_revision: 11,
            ..KEY
        },
        ..stage(&REPLICAS, &BINDINGS)
    };
    let drop_rows = windows(KEY, true);
    let enabled_rows = windows(KEY, false);
    let next_drop_rows = windows(next.key, true);
    let next_enabled_rows = windows(next.key, false);
    let drop = batch(&drop_rows, 1);
    let enabled = batch(&enabled_rows, 2);
    let next_drop = batch(&next_drop_rows, 3);
    let next_enabled = batch(&next_enabled_rows, 4);
    let mut machine = StageMachine::new();
    activate(&mut machine, &spec, &drop, &enabled, &auth);
    machine.stage_fixture(&next, &auth, &live()).unwrap();
    machine
        .observe_fixture(next.key, &next_drop, &auth, &live())
        .unwrap();
    machine
        .observe_fixture(next.key, &next_enabled, &auth, &live())
        .unwrap();
    let native = Live {
        applied: Some(AppliedGeometry {
            key: next.key,
            reported_sequence: 4,
            origins: &ORIGINS,
            seams: &SEAMS,
            removal_committed_and_reported: true,
        }),
        ..live()
    };
    assert_eq!(
        machine.route(&next_enabled_rows[0].identity, &auth, &native),
        Route::AdmittedValid
    );
    assert_eq!(
        CLAIMS[1].kind,
        ClaimKind::Window(WindowClaim {
            lifetime_key: 10501,
            window_id: 501,
            source_layer_id: 111,
            channel_key: 9,
            client_window_key: 10,
            destination: DESTINATION,
            root_claim_key: 1
        })
    );
    assert_eq!(MAX_CLAIMS, MAX_BINDINGS + 1024);
    let overflowing = vec![CLAIMS[0]; MAX_CLAIMS + 1];
    let full = ClaimRegistry {
        revision: 2,
        rows: &overflowing,
        releases: &[],
    };
    assert_eq!(
        machine.reconcile(
            &auth,
            &Live {
                claims: &full,
                ..native
            }
        ),
        Err(Refusal::Overflow)
    );
    assert_eq!(
        machine.route(
            &next_enabled_rows[0].identity,
            &auth,
            &Live {
                claims: &full,
                ..native
            }
        ),
        Route::AdmittedBlocked
    );
}

#[test]
fn removal_only_uses_one_real_absence_batch_then_independent_commit_report_progress() {
    let (auth, clear, mut native) = empty_generation(42, 1);
    native
        .applied
        .as_mut()
        .unwrap()
        .removal_committed_and_reported = false;
    let absent = batch(&[], 1);
    let mut machine = StageMachine::new();
    machine.stage(&clear, &auth, &native).unwrap();
    assert_eq!(
        machine.observe(clear.key, &absent, &auth, &native),
        Err(Refusal::GeometryChanged)
    );
    assert_eq!(machine.phase(), Phase::PendingDropAll);
    native
        .applied
        .as_mut()
        .unwrap()
        .removal_committed_and_reported = true;
    assert_eq!(
        machine.progress(&auth, &native),
        Ok(Transition::Activated(clear.key))
    );
    assert_eq!(machine.progress(&auth, &native), Err(Refusal::Stale));
    assert_eq!(machine.phase(), Phase::Active);
    let mut known = windows(KEY, false)[0].identity;
    known.tag = None;
    known.lineage = None;
    assert_eq!(
        machine.route(&known, &auth, &native),
        Route::AdmittedBlocked
    );
}

#[test]
fn malformed_candidate_shape_fences_old_batches_before_any_ledger_absence_scan() {
    let auth = authority();
    let spec = stage(&REPLICAS, &BINDINGS);
    let oversized = [3; MAX_MIRROR_ROOTS + 1];
    let mut rows = windows(KEY, true);
    rows[0].identity.lineage.as_mut().unwrap().mirror_roots = &oversized;
    let malformed = batch(&rows, 2);
    let valid_rows = windows(KEY, true);
    let older = batch(&valid_rows, 1);
    let mut machine = StageMachine::new();
    machine.stage_fixture(&spec, &auth, &live()).unwrap();
    assert_eq!(
        machine.observe_fixture(KEY, &malformed, &auth, &live()),
        Err(Refusal::Overflow)
    );
    assert_eq!(
        machine.observe_fixture(KEY, &older, &auth, &live()),
        Err(Refusal::Stale)
    );
    assert_eq!(
        machine.route(&rows[0].identity, &auth, &live()),
        Route::AdmittedBlocked
    );
    let placements = vec![PLACEMENTS[0]; 129];
    let invalid = Frame {
        placements: &placements,
        ..DESIRED
    };
    let staged = Stage {
        desired: &invalid,
        ..stage(&REPLICAS, &BINDINGS)
    };
    let native = Live {
        prepared: Some(PreparedGeometry {
            key: KEY,
            desired: &invalid,
            origins: &ORIGINS,
            seams: &SEAMS,
        }),
        ..live()
    };
    assert_eq!(
        StageMachine::new().stage(&staged, &auth, &native),
        Err(Refusal::Overflow)
    );
}

#[test]
fn full_combined_ledger_keeps_history_and_refuses_disjoint_addition_without_eviction() {
    let auth = authority();
    let spec = stage(&REPLICAS, &BINDINGS);
    let roots: Vec<_> = (0..MAX_CLAIMS - 3).map(|i| [20000 + i as u32]).collect();
    let mut claims = CLAIMS.to_vec();
    for (i, root) in roots.iter().enumerate() {
        claims.push(Claim {
            key: 4 + i as u64,
            authority_generation: 42,
            kind: ClaimKind::Root(RootClaim {
                lifetime_key: 20000 + i as u64,
                owned_root_id: root[0],
                source: SOURCE,
                destination: DESTINATION,
                mirror_roots: root,
            }),
        });
    }
    assert_eq!(claims.len(), MAX_CLAIMS);
    let registry = ClaimRegistry {
        revision: 1,
        rows: &claims,
        releases: &[],
    };
    let native = Live {
        claims: &registry,
        ..live()
    };
    let mut machine = StageMachine::new();
    machine.stage_fixture(&spec, &auth, &native).unwrap();
    let mut added = claims.clone();
    added.push(Claim {
        key: MAX_CLAIMS as u64 + 1,
        authority_generation: 42,
        kind: ClaimKind::Root(RootClaim {
            lifetime_key: 50000,
            owned_root_id: 50000,
            source: SOURCE,
            destination: DESTINATION,
            mirror_roots: &[50000],
        }),
    });
    let overflowing = ClaimRegistry {
        revision: 2,
        rows: &added,
        releases: &[],
    };
    let next = Stage {
        key: StageKey { epoch: 2, ..KEY },
        ..stage(&REPLICAS, &BINDINGS)
    };
    assert_eq!(
        machine.stage_fixture(
            &next,
            &auth,
            &Live {
                claims: &overflowing,
                ..live()
            }
        ),
        Err(Refusal::Overflow)
    );
    assert_eq!(machine.pending_key(), Some(KEY));
    let mut known = windows(KEY, false)[0].identity;
    known.tag = None;
    known.lineage = None;
    assert_eq!(
        machine.route(
            &known,
            &auth,
            &Live {
                claims: &overflowing,
                ..live()
            }
        ),
        Route::AdmittedBlocked
    );
}

#[test]
fn fresh_before_watermark_cannot_be_rolled_back_by_none_or_old_applied_proof() {
    let auth = authority();
    let initial = stage(&REPLICAS, &BINDINGS);
    let drop_rows = windows(KEY, true);
    let enabled_rows = windows(KEY, false);
    let drop = batch(&drop_rows, 1);
    let enabled = batch(&enabled_rows, 2);
    let current = Snapshot {
        revision: 11,
        ..CURRENT
    };
    let desired = Frame {
        base_revision: 11,
        ..DESIRED
    };
    let key_b = StageKey {
        geometry_revision: 12,
        epoch: 2,
        ..KEY
    };
    let stage_b = Stage {
        key: key_b,
        current: &current,
        desired: &desired,
        ..stage(&REPLICAS, &BINDINGS)
    };
    let before_b = Live {
        snapshot: &current,
        prepared: Some(PreparedGeometry {
            key: key_b,
            desired: &desired,
            origins: &ORIGINS,
            seams: &SEAMS,
        }),
        ..live()
    };
    let b_drop_rows = windows(key_b, true);
    let b_enabled_rows = windows(key_b, false);
    let b_drop = batch(&b_drop_rows, 3);
    let b_enabled = batch(&b_enabled_rows, 4);
    let native_b = Live {
        applied: Some(AppliedGeometry {
            key: key_b,
            reported_sequence: 4,
            ..live().applied.unwrap()
        }),
        ..before_b
    };
    let mut machine = StageMachine::new();
    activate(&mut machine, &initial, &drop, &enabled, &auth);
    machine.stage(&stage_b, &auth, &before_b).unwrap();
    machine
        .observe_fixture(key_b, &b_drop, &auth, &native_b)
        .unwrap();
    machine
        .observe_fixture(key_b, &b_enabled, &auth, &native_b)
        .unwrap();
    let key_c = StageKey {
        geometry_revision: 13,
        epoch: 3,
        ..KEY
    };
    let stale_c = Stage {
        key: key_c,
        ..stage(&REPLICAS, &BINDINGS)
    };
    let none = Live {
        applied: None,
        prepared: Some(PreparedGeometry {
            key: key_c,
            desired: &DESIRED,
            origins: &ORIGINS,
            seams: &SEAMS,
        }),
        ..live()
    };
    assert_eq!(machine.stage(&stale_c, &auth, &none), Err(Refusal::Stale));
    let fresh_c = Stage {
        key: key_c,
        current: &current,
        desired: &desired,
        ..stage(&REPLICAS, &BINDINGS)
    };
    let rolled_back = Live {
        prepared: Some(PreparedGeometry {
            key: key_c,
            desired: &desired,
            origins: &ORIGINS,
            seams: &SEAMS,
        }),
        ..before_b
    };
    assert_eq!(
        machine.stage(&fresh_c, &auth, &rolled_back),
        Err(Refusal::Stale)
    );
    assert_eq!(machine.active_key(), Some(key_b));
    assert!(auth.owns(&caller(), 42, 100));
    assert_eq!(
        machine.route(&b_enabled_rows[0].identity, &auth, &native_b),
        Route::AdmittedValid
    );
}

#[test]
fn real_frame_has_no_serial_and_request_ids_reset_without_resetting_native_stage_epoch() {
    use external_desktop_broker_core::authority::Admission;
    use external_desktop_broker_core::native_authority::Request;

    let mut auth42 = authority();
    let stage42 = stage(&REPLICAS, &BINDINGS);
    let mut machine = StageMachine::new();
    machine.stage_fixture(&stage42, &auth42, &live()).unwrap();
    let request100 = Request {
        request_id: 100,
        base_revision: 9,
        actual_revision: 9,
        topology_revision: 2,
    };
    assert_eq!(
        auth42.begin_request(&caller(), 42, request100, 100),
        Admission::Accepted
    );
    assert!(machine.revoke(42));
    assert!(auth42.release(&caller(), 42, 100));

    let (mut auth43, stage43, native43) = empty_generation(43, 2);
    let request1 = Request {
        request_id: 1,
        ..request100
    };
    assert_eq!(
        auth43.begin_request(&caller(), 43, request1, 100),
        Admission::Accepted
    );
    // A valid fresh lease/request does NOT make an old global stage epoch new.
    let replay = Stage {
        key: StageKey {
            epoch: KEY.epoch,
            ..stage43.key
        },
        ..stage43
    };
    let replay_native = Live {
        prepared: Some(PreparedGeometry {
            key: replay.key,
            desired: replay.desired,
            origins: &ORIGINS,
            seams: &SEAMS,
        }),
        ..native43
    };
    assert_eq!(
        machine.stage(&replay, &auth43, &replay_native),
        Err(Refusal::Stale)
    );
    machine.stage(&stage43, &auth43, &native43).unwrap();
    assert_eq!(machine.pending_key(), Some(stage43.key));
    assert!(auth43.finish_request(&caller(), &native43.environment, 43, 1, 100));
    assert_eq!(
        auth43.begin_request(
            &caller(),
            43,
            Request {
                request_id: 2,
                ..request1
            },
            100
        ),
        Admission::Accepted
    );

    // The real Frame type has no serial. A new LayerFrame's display-local
    // completion serial may again be1; it is NOT this core's epoch producer.
    let next_frame = Frame { ..*stage43.desired };
    let next_key = StageKey {
        epoch: 3,
        ..stage43.key
    };
    let next = Stage {
        key: next_key,
        desired: &next_frame,
        ..stage43
    };
    let next_native = Live {
        prepared: Some(PreparedGeometry {
            key: next_key,
            desired: &next_frame,
            origins: &ORIGINS,
            seams: &SEAMS,
        }),
        ..native43
    };
    machine.stage(&next, &auth43, &next_native).unwrap();
    assert_eq!(machine.pending_key(), Some(next_key));
}
