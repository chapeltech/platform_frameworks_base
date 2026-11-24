//! Literal transport fixture for the real C exports/Owner/checkpoint/core.
//! The borrowed authority is the real core Authority. No native-origin issuer,
//! WMS, SF, Binder or Android dispatch execution is modeled or claimed here.
use super::*;
use external_desktop_broker_core::native_authority::Authority;
use external_desktop_broker_core::native_frame::{Display, Topology};

#[path = "intent_tests/retirement.rs"]
mod retirement;

fn span<T>(values: &[T]) -> Span<T> {
    Span {
        data: values.as_ptr(),
        len: values.len(),
    }
}
struct Inputs {
    current: Vec<i64>,
    desired: Vec<i64>,
    environment: Vec<i64>,
    package: Vec<u8>,
    roots: Vec<u32>,
    region: Vec<CRect>,
    origins: Vec<Origin>,
    seams: Vec<CSeam>,
    outputs: Vec<COutput>,
    children: Vec<CChild>,
    claims: Vec<CClaim>,
    replicas: Vec<CReplica>,
    bindings: Vec<CBinding>,
    windows: Vec<CWindow>,
    key: Key,
}
impl Inputs {
    fn new() -> Self {
        let mut v = Self {
            current: vec![
                42, 9, 2, 2, 1, 100, 2, 0, 0, 1024, 768, 160, 1, 42, 200, 3, 0, 0, 1280, 720, 320,
                1, 42, 7, 100, 900, 100, 1088, 400, 1, 1, 1, 1, 1, 0,
            ],
            desired: vec![42, 9, 2, 100, 7, 1, 0, 7, 100, 900, 100, 1088, 400, 1, 1, 0],
            environment: vec![
                42, 9, 2, 2, 0, 100, 2, 0, 0, 1024, 768, 160, 1, 42, 200, 3, 0, 0, 1280, 720, 320,
                1, 42,
            ],
            package: b"android.externaldesktop.authenticated".to_vec(),
            roots: vec![3, 14],
            region: vec![CRect {
                left: 0,
                top: 100,
                right: 64,
                bottom: 400,
            }],
            origins: vec![
                Origin {
                    token: 100,
                    x: 0,
                    y: 0,
                },
                Origin {
                    token: 200,
                    x: 1024,
                    y: 0,
                },
            ],
            seams: vec![CSeam {
                source: End {
                    token: 100,
                    incarnation: 11,
                },
                destination: End {
                    token: 200,
                    incarnation: 22,
                },
                edge: 1,
                start: 0,
                end: 720,
            }],
            outputs: vec![
                COutput {
                    token: 100,
                    incarnation: 11,
                    rotation: 0,
                },
                COutput {
                    token: 200,
                    incarnation: 22,
                    rotation: 0,
                },
            ],
            children: (0..2)
                .map(|n| CChild {
                    task: 7,
                    child: 1000 + n,
                    layer: 111 + n as u32,
                    channel: 9,
                    client: 10,
                    participation: 0,
                })
                .collect(),
            claims: vec![],
            replicas: vec![],
            bindings: vec![],
            windows: vec![],
            key: Key {
                generation: 42,
                atlas: 7,
                geometry: 10,
                epoch: 1,
            },
        };
        let source = End {
            token: 100,
            incarnation: 11,
        };
        let destination = End {
            token: 200,
            incarnation: 22,
        };
        v.claims.push(CClaim {
            key: 1,
            generation: 42,
            kind: 0,
            lifetime: 10000,
            root_id: 14,
            source,
            destination,
            roots: span(&v.roots),
            window_id: 0,
            source_layer: 0,
            channel: 0,
            client: 0,
            root_claim: 0,
        });
        for n in 0..2 {
            v.claims.push(CClaim {
                key: 2 + n,
                generation: 42,
                kind: 1,
                lifetime: 10501 + n,
                root_id: 0,
                source: End {
                    token: 0,
                    incarnation: 0,
                },
                destination,
                roots: span(&[]),
                window_id: 501 + n as i32,
                source_layer: 111 + n as u32,
                channel: 9,
                client: 10,
                root_claim: 1,
            });
        }
        let crop = v.region[0];
        let stock = Stock {
            input_config: 0x200,
            drop_mode: 0,
            candidate: 1,
        };
        v.replicas.push(CReplica {
            key: 77,
            task: 7,
            owner_display: 100,
            destination_display: 200,
            source_rect: CRect {
                left: 124,
                top: 0,
                right: 188,
                bottom: 300,
            },
            destination_rect: crop,
            input: 1,
            z: 0,
            source,
            destination,
            roots: span(&v.roots),
            root_claim: 1,
        });
        for n in 0..2 {
            v.bindings.push(CBinding {
                child: 1000 + n,
                presentation: 77,
                transform: [1., 0., 0., 1., 0., 100.],
                crop,
                region: span(&v.region),
                stock,
            });
            v.windows.push(CWindow {
                identity: Identity {
                    id: 501 + n as i32,
                    lifetime: 10501 + n,
                    channel: 9,
                    client: 10,
                    destination,
                    has_tag: 0,
                    tag: v.key,
                    presentation: 77,
                    has_lineage: 1,
                    source_layer: 111 + n as u32,
                    roots: span(&v.roots),
                },
                transform: [1., 0., 0., 1., 0., 100.],
                crop,
                region: span(&v.region),
                stock,
                external_desktop_drop: 1,
            });
        }
        v
    }
    fn intent(&self) -> InputIntent {
        InputIntent {
            uid: 10152,
            user: 0,
            package_name: span(&self.package),
            signer: [0xab; 32],
            shared_uid: 0,
            active_user: 0,
            enabled: 1,
            locked: 0,
            now: 100,
            atlas_revision: 7,
            lease_generation: 42,
            lease_uid: 10152,
            lease_user: 0,
            expires_at: 1000,
            environment_snapshot: span(&self.environment),
            current: span(&self.current),
            desired: span(&self.desired),
            outputs: span(&self.outputs),
            origins: span(&self.origins),
            seams: span(&self.seams),
            observed_outputs: span(&self.outputs),
        }
    }
    fn stage(&self) -> InputStage {
        InputStage {
            key: self.key,
            lease_generation: 42,
            lease_uid: 10152,
            lease_user: 0,
            expires_at: 1000,
            current: span(&self.current),
            desired: span(&self.desired),
            origins: span(&self.origins),
            replicas: span(&self.replicas),
            bindings: span(&self.bindings),
            seams: span(&self.seams),
            structural_bindings: span(&[]),
        }
    }
    fn live(&self, actual: &[i64], report: i64) -> InputLive {
        InputLive {
            uid: 10152,
            user: 0,
            package_name: span(&self.package),
            signer: [0xab; 32],
            shared_uid: 0,
            active_user: 0,
            enabled: 1,
            locked: 0,
            now: 100,
            environment_snapshot: span(&self.environment),
            current: span(actual),
            outputs: span(&self.outputs),
            children: span(&self.children),
            prepared: 1,
            prepared_key: self.key,
            prepared_desired: span(&self.desired),
            prepared_origins: span(&self.origins),
            prepared_seams: span(&self.seams),
            applied: u8::from(report > 0),
            applied_key: self.key,
            reported_sequence: report,
            applied_origins: span(&self.origins),
            applied_seams: span(&self.seams),
            removal_committed_and_reported: 0,
            registry_revision: 1,
            claims: span(&self.claims),
            releases: span(&[]),
        }
    }
    fn batch(&self, sequence: i64) -> InputBatch {
        InputBatch {
            sequence,
            observed_at: 100,
            complete: 1,
            windows: span(&self.windows),
            structurals: span(&[]),
        }
    }
}
fn authority() -> Authority<'static> {
    let mut a = Authority::new("android.externaldesktop.authenticated", [0xab; 32], 42).unwrap();
    let displays = [
        Display {
            token: 100,
            display_id: 2,
            bounds: Rect {
                left: 0,
                top: 0,
                right: 1024,
                bottom: 768,
            },
            density_dpi: 160,
            secure: true,
            shell_generation: 42,
        },
        Display {
            token: 200,
            display_id: 3,
            bounds: Rect {
                left: 0,
                top: 0,
                right: 1280,
                bottom: 720,
            },
            density_dpi: 320,
            secure: true,
            shell_generation: 42,
        },
    ];
    a.open(
        &Caller {
            uid: 10152,
            user_id: 0,
            package_name: "android.externaldesktop.authenticated",
            signer_sha256: [0xab; 32],
            shared_uid: false,
        },
        &Environment {
            active_user_id: 0,
            user_enabled: true,
            locked: false,
            topology: Topology {
                revision: 2,
                displays: &displays,
            },
        },
        external_desktop_broker_core::API_VERSION,
        100,
    )
    .unwrap();
    a
}
struct OwnedContext(*mut Context);
impl Drop for OwnedContext {
    fn drop(&mut self) {
        unsafe { external_desktop_stage_destroy(self.0) }
    }
}

#[test]
fn real_ffi_renewal_copies_and_checkpoints_one_bounded_same_geometry_intent() {
    let a = authority();
    with_authority_view(&a, |authority| unsafe {
        let c = OwnedContext(external_desktop_stage_create());
        let mut result = ResultValue::default();
        let mut original = Inputs::new();
        assert_eq!(external_desktop_stage_admit_intent(c.0, authority, &original.intent(), &mut result), 1);
        assert_eq!(result.refusal, 0);
        let handle = result.intent_handle;
        original.current.fill(-999); original.desired.fill(-999); drop(original);
        // More than MAX_SLOTS: every completed call must prune replaced owners.
        for sequence in 1..=32 {
            let mut values = Inputs::new();
            let renewal = InputIntent { now: 100 + 50 * sequence,
                expires_at: 1000 + 100 * sequence, ..values.intent() };
            assert_eq!(external_desktop_stage_renew_intent(c.0, authority, &renewal, handle, &mut result), 1);
            assert_eq!((result.refusal, result.intent_handle), (0, handle));
            values.current.fill(-888); values.desired.fill(-888); drop(values);
        }
        let values = Inputs::new();
        let observed = InputIntent { now: 1800, ..values.intent() };
        let mut rows = [CPresentation::default(); 2];
        let mut length = 0;
        assert_eq!(external_desktop_stage_intent_plan(c.0, authority, &observed, handle,
            rows.as_mut_ptr(), rows.len(), &mut length, &mut result), 1);
        assert_eq!((result.refusal, length, rows[0].source_rect.left), (0, 1, 124));
        let invalid = InputIntent { expires_at: 4300, atlas_revision: 8, ..observed };
        assert_eq!(external_desktop_stage_renew_intent(c.0, authority, &invalid, handle, &mut result), 1);
        assert_eq!((result.refusal, result.intent_handle), (1, handle));
        let expired = InputIntent { now: 4200, expires_at: 4300, ..values.intent() };
        assert_eq!(external_desktop_stage_renew_intent(c.0, authority, &expired, handle, &mut result), 1);
        assert_eq!((result.refusal, result.intent_handle), (4, 0));
    });
}

#[test]
fn intent_plan_reads_owned_proof_not_proposed_geometry_and_refuses_stale_or_short_output() {
    let a = authority();
    with_authority_view(&a, |authority| unsafe {
        let c = OwnedContext(external_desktop_stage_create());
        let mut result = ResultValue::default();
        let mut original = Inputs::new();
        assert_eq!(external_desktop_stage_admit_intent(c.0, authority, &original.intent(), &mut result), 1);
        assert_eq!(result.refusal, 0);
        let handle = result.intent_handle;
        original.current.fill(-999); original.desired.fill(-999); drop(original);
        let mut observation = Inputs::new();
        // This well-formed different proposal is NOT the Context's admitted
        // geometry. Only its independent current authority environment is lent.
        observation.desired[9] = 950;
        let mut rows = [CPresentation::default(); 2];
        rows[1].task = -777;
        let mut length = usize::MAX;
        assert_eq!(external_desktop_stage_intent_plan(c.0, authority, &observation.intent(), handle,
            rows.as_mut_ptr(), rows.len(), &mut length, &mut result), 1);
        assert_eq!((result.refusal, length), (0, 1));
        assert_eq!((rows[0].task, rows[0].owner_display, rows[0].destination_display), (7,100,200));
        assert_eq!((rows[0].source_rect.left, rows[0].source_rect.right), (124,188));
        assert_eq!((rows[0].destination_rect.left, rows[0].destination_rect.right), (0,64));
        assert_eq!((rows[0].input, rows[0].z, rows[1].task), (1,0,-777));
        for bad in [0,handle+1] {
            assert_eq!(external_desktop_stage_intent_plan(c.0, authority, &observation.intent(), bad,
                rows.as_mut_ptr(), rows.len(), &mut length, &mut result), 1);
            assert_eq!((result.refusal,length,rows[1].task), (3,0,-777));
        }
        assert_eq!(external_desktop_stage_intent_plan(c.0, authority, &observation.intent(), handle,
            std::ptr::null_mut(), 0, &mut length, &mut result), 1);
        assert_eq!((result.refusal,length), (2,0));
        let mut lost = observation.intent(); lost.enabled = 0;
        assert_eq!(external_desktop_stage_intent_plan(c.0, authority, &lost, handle,
            rows.as_mut_ptr(), rows.len(), &mut length, &mut result), 1);
        assert_eq!((result.refusal,length), (4,0));
        assert_eq!(external_desktop_stage_intent_plan(c.0, authority, &observation.intent(), handle,
            rows.as_mut_ptr(), rows.len(), &mut length, &mut result), 1);
        assert_eq!((result.refusal,length), (3,0)); // old good cannot revive retired authority
    });
}

#[test]
fn real_ffi_preserves_original_copied_intent_and_checkpoints_b0_floor_through_b1_b2() {
    let a = authority();
    with_authority_view(&a, |authority| unsafe {
        let c = OwnedContext(external_desktop_stage_create());
        let mut result = ResultValue::default();
        let mut initial = Inputs::new();
        assert_eq!(
            external_desktop_stage_admit_intent(c.0, authority, &initial.intent(), &mut result),
            1
        );
        assert_eq!(result.refusal, 0);
        let handle = result.intent_handle;
        assert_ne!(handle, 0);
        // Destroy caller-owned values. Neither Frame.base nor original current
        // can be recovered by borrowing these again after this call.
        initial.current.fill(-999);
        initial.desired.fill(-999);
        drop(initial);
        let mut v = Inputs::new();
        let mut actual = v.current.clone();
        actual[1] = 10;
        let b0 = v.batch(10);
        let stage = v.stage();
        let live = v.live(&actual, 0);
        assert_eq!(
            external_desktop_stage_seal_input_epoch(c.0, authority, &live, handle, &stage, &b0, &mut result),
            1
        );
        assert_eq!(result.refusal, 0);
        assert_eq!(result.phase, 1);
        assert_eq!(
            external_desktop_stage_observe(
                c.0,
                authority,
                &v.live(&actual, 10),
                v.key,
                &b0,
                &mut result
            ),
            1
        );
        assert_eq!(result.refusal, 3); // Same equal-ms B0 is NOT tagged B1.
        for w in &mut v.windows {
            w.identity.has_tag = 1;
        }
        assert_eq!(
            external_desktop_stage_observe(
                c.0,
                authority,
                &v.live(&actual, 11),
                v.key,
                &v.batch(11),
                &mut result
            ),
            1
        );
        assert_eq!(result.refusal, 0);
        assert_eq!(result.transition, 1);
        for w in &mut v.windows {
            w.external_desktop_drop = 0;
        }
        assert_eq!(
            external_desktop_stage_observe(
                c.0,
                authority,
                &v.live(&actual, 12),
                v.key,
                &v.batch(12),
                &mut result
            ),
            1
        );
        assert_eq!(result.refusal, 0);
        assert_eq!(result.transition, 2);
        assert_eq!(v.desired[1], 9);
    });
}

#[test]
fn real_ffi_refuses_foreign_handle_rebased_frame_and_tagged_bootstrap() {
    let a = authority();
    with_authority_view(&a, |authority| unsafe {
        for fault in 0..3 {
            let c = OwnedContext(external_desktop_stage_create());
            let mut out = ResultValue::default();
            let mut v = Inputs::new();
            assert_eq!(
                external_desktop_stage_admit_intent(c.0, authority, &v.intent(), &mut out),
                1
            );
            assert_eq!(out.refusal, 0);
            let handle = out.intent_handle + u64::from(fault == 0);
            let mut actual = v.current.clone();
            actual[1] = 10;
            if fault == 1 {
                v.desired[1] = 10;
            }
            if fault == 2 {
                v.windows[0].identity.has_tag = 1;
            }
            assert_eq!(
                external_desktop_stage_seal_input_epoch(
                    c.0,
                    authority,
                    &v.live(&actual, 0),
                    handle,
                    &v.stage(),
                    &v.batch(10),
                    &mut out
                ),
                1
            );
            assert_ne!(out.refusal, 0);
            assert_eq!(out.has_pending, 0);
        }
    });
}

#[test]
fn preapply_ffi_strict_boolean_and_null_spans_need_no_fake_live() {
    let a = authority();
    with_authority_view(&a, |authority| unsafe {
        let c = OwnedContext(external_desktop_stage_create());
        let mut out = ResultValue::default();
        let v = Inputs::new();
        let mut input = v.intent();
        input.enabled = 2;
        assert_eq!(
            external_desktop_stage_admit_intent(c.0, authority, &input, &mut out),
            0
        );
        let mut input = v.intent();
        input.current = Span {
            data: std::ptr::null(),
            len: 1,
        };
        assert_eq!(
            external_desktop_stage_admit_intent(c.0, authority, &input, &mut out),
            0
        );
        assert_eq!(
            external_desktop_stage_admit_intent(c.0, authority, &v.intent(), &mut out),
            1
        );
        assert_eq!(out.refusal, 0);
    });
}

#[test]
fn malformed_proposed_outputs_do_not_revoke_independently_valid_observation() {
    let a = authority();
    with_authority_view(&a, |authority| unsafe {
        let c = OwnedContext(external_desktop_stage_create());
        let mut out = ResultValue::default();
        let v = Inputs::new();
        assert_eq!(
            external_desktop_stage_admit_intent(c.0, authority, &v.intent(), &mut out),
            1
        );
        let handle = out.intent_handle;
        let mut invalid = v.intent();
        invalid.atlas_revision = 8;
        invalid.outputs = span(&[]); // observed_outputs remains the real full table.
        assert_eq!(
            external_desktop_stage_admit_intent(c.0, authority, &invalid, &mut out),
            1
        );
        assert_eq!(out.refusal, 1);
        assert_eq!(out.intent_handle, handle);
        assert_eq!(out.revoked, 0);
        let mut actual = v.current.clone();
        actual[1] = 10;
        assert_eq!(
            external_desktop_stage_seal_input_epoch(
                c.0,
                authority,
                &v.live(&actual, 0),
                handle,
                &v.stage(),
                &v.batch(10),
                &mut out
            ),
            1
        );
        assert_eq!(out.refusal, 0);
    });
}
