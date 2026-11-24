//! Shared private owned storage for the ACTUAL allocation-free StageMachine.
//!
//! No borrowed value survives `call`: checkpoint keys/scalars are the only
//! persistent machine state. All tables, nested roots and regions are copied.
//! No native authority producer, transaction, publication or input hook exists.
use std::mem::size_of;
use external_desktop_broker_core::authority::Caller;
use external_desktop_broker_core::layout::Rect;
use external_desktop_broker_core::native_authority::{Environment, Lease};
use external_desktop_broker_core::native_frame::{
    Display, Frame, Placement, ShellRegion, Snapshot, Task, Topology, MAX_DISPLAYS,
    MAX_SHELL_REGIONS,
};
use external_desktop_broker_core::native_presentations::{Presentation, ViewportOrigin, MAX_PRESENTATIONS};
use external_desktop_broker_core::native_stage::storage::{CapturedLive, Checkpoint, Slot, Views};
use external_desktop_broker_core::native_stage::*;
use external_desktop_broker_core::MAX_TASKS;

// Counted retained/incoming value bytes, NOT allocator overhead or a hard RSS
// guarantee. Short-lived view vectors are additionally bounded by the same row
// limits; the separate test/runtime supervisor must enforce sampled RSS bounds.
const COPY_CAP: usize = 64 * 1024 * 1024;
// Eight legacy roots + intent + three incoming seal values + the independent
// retirement registry. The retained/incoming byte budget remains64MiB total.
const MAX_SLOTS: usize = 13;

struct Budget(usize);
impl Budget {
    fn copy<T: Copy>(&mut self, values: &[T], max: usize) -> Result<Box<[T]>, Refusal> {
        if values.len() > max {
            return Err(Refusal::Overflow);
        }
        let bytes = values
            .len()
            .checked_mul(size_of::<T>())
            .ok_or(Refusal::Overflow)?;
        self.charge(bytes)?;
        let mut result = Vec::new();
        result
            .try_reserve_exact(values.len())
            .map_err(|_| Refusal::Overflow)?;
        result.extend_from_slice(values);
        Ok(result.into_boxed_slice())
    }
    fn charge(&mut self, n: usize) -> Result<(), Refusal> {
        self.0 = self
            .0
            .checked_add(n)
            .filter(|v| *v <= COPY_CAP)
            .ok_or(Refusal::Overflow)?;
        Ok(())
    }
}

struct SnapshotValue {
    generation: i64,
    revision: i64,
    topology: i64,
    displays: Box<[Display]>,
    tasks: Box<[Task]>,
}
impl SnapshotValue {
    fn copy(v: &Snapshot<'_>, b: &mut Budget) -> Result<Self, Refusal> {
        Ok(Self {
            generation: v.generation,
            revision: v.revision,
            topology: v.topology.revision,
            displays: b.copy(v.topology.displays, MAX_DISPLAYS)?,
            tasks: b.copy(v.tasks, MAX_TASKS)?,
        })
    }
    fn view(&self) -> Snapshot<'_> {
        Snapshot {
            generation: self.generation,
            revision: self.revision,
            topology: Topology {
                revision: self.topology,
                displays: &self.displays,
            },
            tasks: &self.tasks,
        }
    }
}
struct FrameValue {
    generation: i64,
    base: i64,
    topology: i64,
    focus_display: i64,
    focus_task: i64,
    placements: Box<[Placement]>,
    shell: Box<[ShellRegion]>,
}
impl FrameValue {
    fn copy(v: &Frame<'_>, b: &mut Budget) -> Result<Self, Refusal> {
        Ok(Self {
            generation: v.generation,
            base: v.base_revision,
            topology: v.topology_revision,
            focus_display: v.focused_display_token,
            focus_task: v.focused_token,
            placements: b.copy(v.placements, MAX_TASKS)?,
            shell: b.copy(v.shell_regions, MAX_SHELL_REGIONS)?,
        })
    }
    fn view(&self) -> Frame<'_> {
        Frame {
            generation: self.generation,
            base_revision: self.base,
            topology_revision: self.topology,
            focused_display_token: self.focus_display,
            focused_token: self.focus_task,
            placements: &self.placements,
            shell_regions: &self.shell,
        }
    }
}
struct ReplicaValue {
    key: u64,
    geometry: Presentation,
    source: Endpoint,
    destination: Endpoint,
    roots: Box<[u32]>,
    claim: u64,
}
impl ReplicaValue {
    fn view(&self) -> Replica<'_> {
        Replica {
            presentation_key: self.key,
            geometry: self.geometry,
            source: self.source,
            destination: self.destination,
            mirror_roots: &self.roots,
            root_claim_key: self.claim,
        }
    }
}
struct BindingValue {
    child: u64,
    presentation: u64,
    transform: Transform,
    crop: Rect,
    region: Box<[Rect]>,
    stock: StockState,
}
impl BindingValue {
    fn view(&self) -> Binding<'_> {
        Binding {
            child_key: self.child,
            presentation_key: self.presentation,
            transform: self.transform,
            crop: self.crop,
            region: &self.region,
            stock: self.stock,
        }
    }
}
struct StructuralBindingValue {
    claim: u64,
    presentation: u64,
    transform: Transform,
    crop: Rect,
    region: Box<[Rect]>,
    stock: StockState,
    snapshot_can_receive_input: bool,
}
impl StructuralBindingValue {
    fn view(&self) -> StructuralBinding<'_> {
        StructuralBinding {
            claim_key: self.claim, presentation_key: self.presentation,
            transform: self.transform, crop: self.crop, region: &self.region,
            stock: self.stock, snapshot_can_receive_input: self.snapshot_can_receive_input,
        }
    }
}
struct StageValue {
    key: StageKey,
    lease: Lease,
    expires: i64,
    current: SnapshotValue,
    desired: FrameValue,
    origins: Box<[ViewportOrigin]>,
    replicas: Vec<ReplicaValue>,
    bindings: Vec<BindingValue>,
    structural_bindings: Vec<StructuralBindingValue>,
    seams: Box<[Seam]>,
}
struct StageParts<'a> {
    current: Snapshot<'a>,
    desired: Frame<'a>,
    replicas: Vec<Replica<'a>>,
    bindings: Vec<Binding<'a>>,
    structural_bindings: Vec<StructuralBinding<'a>>,
}
impl StageValue {
    fn copy(v: &Stage<'_>, b: &mut Budget) -> Result<Self, Refusal> {
        if v.replicas.len() > MAX_PRESENTATIONS || v.bindings.len().checked_add(v.structural_bindings.len()).is_none_or(|n| n > MAX_BINDINGS) {
            return Err(Refusal::Overflow);
        }
        b.charge(
            size_of::<Self>()
                + v.replicas.len() * size_of::<ReplicaValue>()
                + v.bindings.len() * size_of::<BindingValue>()
                + v.structural_bindings.len() * size_of::<StructuralBindingValue>(),
        )?;
        let mut replicas = Vec::new();
        replicas
            .try_reserve_exact(v.replicas.len())
            .map_err(|_| Refusal::Overflow)?;
        for r in v.replicas {
            replicas.push(ReplicaValue {
                key: r.presentation_key,
                geometry: r.geometry,
                source: r.source,
                destination: r.destination,
                roots: b.copy(r.mirror_roots, MAX_MIRROR_ROOTS)?,
                claim: r.root_claim_key,
            });
        }
        let mut bindings = Vec::new();
        bindings
            .try_reserve_exact(v.bindings.len())
            .map_err(|_| Refusal::Overflow)?;
        let mut rects = 0usize;
        for r in v.bindings {
            rects = rects
                .checked_add(r.region.len())
                .filter(|n| *n <= MAX_RECTS)
                .ok_or(Refusal::Overflow)?;
            bindings.push(BindingValue {
                child: r.child_key,
                presentation: r.presentation_key,
                transform: r.transform,
                crop: r.crop,
                region: b.copy(r.region, MAX_RECTS_PER_WINDOW)?,
                stock: r.stock,
            });
        }
        let mut structural_bindings = Vec::new();
        structural_bindings.try_reserve_exact(v.structural_bindings.len()).map_err(|_| Refusal::Overflow)?;
        for r in v.structural_bindings {
            rects = rects.checked_add(r.region.len()).filter(|n| *n <= MAX_RECTS).ok_or(Refusal::Overflow)?;
            structural_bindings.push(StructuralBindingValue {
                claim: r.claim_key, presentation: r.presentation_key,
                transform: r.transform, crop: r.crop, region: b.copy(r.region, MAX_RECTS_PER_WINDOW)?,
                stock: r.stock, snapshot_can_receive_input: r.snapshot_can_receive_input,
            });
        }
        Ok(Self {
            key: v.key,
            lease: v.lease,
            expires: v.expires_at,
            current: SnapshotValue::copy(v.current, b)?,
            desired: FrameValue::copy(v.desired, b)?,
            origins: b.copy(v.origins, MAX_DISPLAYS)?,
            replicas,
            bindings,
            structural_bindings,
            seams: b.copy(v.seams, MAX_PRESENTATIONS)?,
        })
    }
    fn parts(&self) -> StageParts<'_> {
        StageParts {
            current: self.current.view(),
            desired: self.desired.view(),
            replicas: self.replicas.iter().map(ReplicaValue::view).collect(),
            bindings: self.bindings.iter().map(BindingValue::view).collect(),
            structural_bindings: self.structural_bindings.iter().map(StructuralBindingValue::view).collect(),
        }
    }
    fn view<'a>(&'a self, p: &'a StageParts<'a>) -> Stage<'a> {
        Stage {
            key: self.key,
            lease: self.lease,
            expires_at: self.expires,
            current: &p.current,
            desired: &p.desired,
            origins: &self.origins,
            replicas: &p.replicas,
            bindings: &p.bindings,
            structural_bindings: &p.structural_bindings,
            seams: &self.seams,
        }
    }
}

struct IntentValue {
    atlas: i64, lease: Lease, expires: i64,
    uid: i32, user: i32, package: Box<[u8]>, signer: [u8; 32], shared: bool,
    current: SnapshotValue, desired: FrameValue,
    origins: Box<[ViewportOrigin]>, seams: Box<[Seam]>, outputs: Box<[Output]>,
}
struct IntentParts<'a> { current: Snapshot<'a>, desired: Frame<'a> }
impl IntentValue {
    fn copy(v: &Intent<'_>, b: &mut Budget) -> Result<Self, Refusal> {
        b.charge(size_of::<Self>())?;
        Ok(Self { atlas: v.atlas_revision, lease: v.lease, expires: v.expires_at,
            uid: v.caller.uid, user: v.caller.user_id,
            package: b.copy(v.caller.package_name.as_bytes(), 255)?,
            signer: v.caller.signer_sha256, shared: v.caller.shared_uid,
            current: SnapshotValue::copy(v.current, b)?, desired: FrameValue::copy(v.desired, b)?,
            origins: b.copy(v.origins, MAX_DISPLAYS)?, seams: b.copy(v.seams, MAX_PRESENTATIONS)?,
            outputs: b.copy(v.outputs, MAX_DISPLAYS)? })
    }
    fn parts(&self) -> IntentParts<'_> {
        IntentParts { current: self.current.view(), desired: self.desired.view() }
    }
    fn view<'a>(&'a self, p: &'a IntentParts<'a>) -> Intent<'a> {
        Intent { atlas_revision: self.atlas, lease: self.lease, expires_at: self.expires,
            caller: Caller { uid: self.uid, user_id: self.user,
                package_name: std::str::from_utf8(&self.package).expect("copied Rust str"),
                signer_sha256: self.signer, shared_uid: self.shared },
            current: &p.current, desired: &p.desired, origins: &self.origins,
            seams: &self.seams, outputs: &self.outputs }
    }
}

enum ClaimValue {
    Root {
        lifetime: u64,
        id: u32,
        source: Endpoint,
        destination: Endpoint,
        roots: Box<[u32]>,
    },
    Window(WindowClaim),
    Structural(StructuralClaim),
}
struct OwnedClaim {
    key: u64,
    generation: i64,
    kind: ClaimValue,
}
impl OwnedClaim {
    fn copy(v: Claim<'_>, b: &mut Budget) -> Result<Self, Refusal> {
        Ok(Self {
            key: v.key,
            generation: v.authority_generation,
            kind: match v.kind {
                ClaimKind::Root(r) => ClaimValue::Root {
                    lifetime: r.lifetime_key,
                    id: r.owned_root_id,
                    source: r.source,
                    destination: r.destination,
                    roots: b.copy(r.mirror_roots, MAX_MIRROR_ROOTS)?,
                },
                ClaimKind::Window(w) => ClaimValue::Window(w),
                ClaimKind::Structural(s) => ClaimValue::Structural(s),
            },
        })
    }
    fn view(&self) -> Claim<'_> {
        Claim {
            key: self.key,
            authority_generation: self.generation,
            kind: match &self.kind {
                ClaimValue::Root {
                    lifetime,
                    id,
                    source,
                    destination,
                    roots,
                } => ClaimKind::Root(RootClaim {
                    lifetime_key: *lifetime,
                    owned_root_id: *id,
                    source: *source,
                    destination: *destination,
                    mirror_roots: roots,
                }),
                ClaimValue::Window(w) => ClaimKind::Window(*w),
                ClaimValue::Structural(s) => ClaimKind::Structural(*s),
            },
        }
    }
}
struct ReleaseValue {
    claim: OwnedClaim,
    retired: bool,
    fence: u64,
    report: i64,
    submissions: bool,
    drained: bool,
}

struct RegistryValue {
    revision: u64,
    claims: Vec<OwnedClaim>,
    releases: Vec<ReleaseValue>,
}
struct RegistryParts<'a> {
    claims: Vec<Claim<'a>>,
    releases: Vec<ReleaseProof<'a>>,
}
impl RegistryValue {
    fn copy_rows(v: &ClaimRegistry<'_>, b: &mut Budget)
            -> Result<(Vec<OwnedClaim>, Vec<ReleaseValue>), Refusal> {
        if v.rows.len() > MAX_CLAIMS || v.releases.len() > MAX_CLAIMS {
            return Err(Refusal::Overflow);
        }
        let mut claims = Vec::new();
        claims.try_reserve_exact(v.rows.len()).map_err(|_| Refusal::Overflow)?;
        for c in v.rows { claims.push(OwnedClaim::copy(*c, b)?); }
        let mut releases = Vec::new();
        releases.try_reserve_exact(v.releases.len()).map_err(|_| Refusal::Overflow)?;
        for r in v.releases {
            releases.push(ReleaseValue { claim: OwnedClaim::copy(r.claim, b)?,
                retired: r.object_retired, fence: r.committed_removal_fence,
                report: r.reported_sequence, submissions: r.all_referencing_submissions_fenced,
                drained: r.all_epoch_streams_queues_tails_drained });
        }
        Ok((claims, releases))
    }
    fn parts_from<'a>(claims: &'a [OwnedClaim], releases: &'a [ReleaseValue]) -> RegistryParts<'a> {
        RegistryParts { claims: claims.iter().map(OwnedClaim::view).collect(),
            releases: releases.iter().map(|r| ReleaseProof { claim: r.claim.view(),
                object_retired: r.retired, committed_removal_fence: r.fence,
                reported_sequence: r.report, all_referencing_submissions_fenced: r.submissions,
                all_epoch_streams_queues_tails_drained: r.drained }).collect() }
    }
    fn parts(&self) -> RegistryParts<'_> { Self::parts_from(&self.claims, &self.releases) }
    fn view<'a>(&'a self, p: &'a RegistryParts<'a>) -> ClaimRegistry<'a> {
        ClaimRegistry { revision: self.revision, rows: &p.claims, releases: &p.releases }
    }
    fn copy(v: &ClaimRegistry<'_>, b: &mut Budget) -> Result<Self, Refusal> {
        if v.rows.len() > MAX_CLAIMS || v.releases.len() > MAX_CLAIMS {
            return Err(Refusal::Overflow);
        }
        b.charge(size_of::<Self>() + v.rows.len() * size_of::<OwnedClaim>()
            + v.releases.len() * size_of::<ReleaseValue>())?;
        let (claims, releases) = Self::copy_rows(v, b)?;
        Ok(Self { revision: v.revision, claims, releases })
    }
}

/// Standalone PRIVATE structural validation. Uses the same bounded owning
/// claim copy as Live, without constructing a fake Live or retaining anything.
pub(crate) fn validate_claim_registry(revision: u64, input: &[Claim<'_>]) -> Result<(), Refusal> {
    if input.len() > MAX_CLAIMS { return Err(Refusal::Overflow); }
    let mut budget = Budget(0);
    budget.charge(input.len().checked_mul(size_of::<OwnedClaim>()).ok_or(Refusal::Overflow)?)?;
    let mut owned = Vec::new();
    owned.try_reserve_exact(input.len()).map_err(|_| Refusal::Overflow)?;
    for value in input { owned.push(OwnedClaim::copy(*value, &mut budget)?); }
    let mut rows = Vec::new();
    rows.try_reserve_exact(owned.len()).map_err(|_| Refusal::Overflow)?;
    rows.extend(owned.iter().map(OwnedClaim::view));
    ClaimRegistry { revision, rows: &rows, releases: &[] }.validate_ownership_rows()
}
type PreparedValue = (StageKey, FrameValue, Box<[ViewportOrigin]>, Box<[Seam]>);
type AppliedValue = (StageKey, i64, Box<[ViewportOrigin]>, Box<[Seam]>, bool);
struct LiveValue {
    uid: i32,
    user: i32,
    package: String,
    signer: [u8; 32],
    shared: bool,
    active_user: i32,
    enabled: bool,
    locked: bool,
    topology_revision: i64,
    displays: Box<[Display]>,
    outputs: Box<[Output]>,
    children: Box<[Child]>,
    snapshot: SnapshotValue,
    prepared: Option<PreparedValue>,
    applied: Option<AppliedValue>,
    revision: u64,
    claims: Vec<OwnedClaim>,
    releases: Vec<ReleaseValue>,
    now: i64,
}
struct LiveParts<'a> {
    snapshot: Snapshot<'a>,
    desired: Option<Frame<'a>>,
    claims: Vec<Claim<'a>>,
    releases: Vec<ReleaseProof<'a>>,
}
impl LiveValue {
    fn copy(v: &Live<'_>, b: &mut Budget) -> Result<Self, Refusal> {
        if v.caller.package_name.len() > 255
            || v.claims.rows.len() > MAX_CLAIMS
            || v.claims.releases.len() > MAX_CLAIMS
        {
            return Err(Refusal::Overflow);
        }
        b.charge(
            size_of::<Self>()
                + v.caller.package_name.len()
                + v.claims.rows.len() * size_of::<OwnedClaim>()
                + v.claims.releases.len() * size_of::<ReleaseValue>(),
        )?;
        let (claims, releases) = RegistryValue::copy_rows(v.claims, b)?;
        Ok(Self {
            uid: v.caller.uid,
            user: v.caller.user_id,
            package: v.caller.package_name.to_owned(),
            signer: v.caller.signer_sha256,
            shared: v.caller.shared_uid,
            active_user: v.environment.active_user_id,
            enabled: v.environment.user_enabled,
            locked: v.environment.locked,
            topology_revision: v.environment.topology.revision,
            displays: b.copy(v.environment.topology.displays, MAX_DISPLAYS)?,
            outputs: b.copy(v.outputs, MAX_DISPLAYS)?,
            children: b.copy(v.children, MAX_BINDINGS)?,
            snapshot: SnapshotValue::copy(v.snapshot, b)?,
            prepared: v
                .prepared
                .map(|p| {
                    Ok((
                        p.key,
                        FrameValue::copy(p.desired, b)?,
                        b.copy(p.origins, MAX_DISPLAYS)?,
                        b.copy(p.seams, MAX_PRESENTATIONS)?,
                    ))
                })
                .transpose()?,
            applied: v
                .applied
                .map(|a| {
                    Ok((
                        a.key,
                        a.reported_sequence,
                        b.copy(a.origins, MAX_DISPLAYS)?,
                        b.copy(a.seams, MAX_PRESENTATIONS)?,
                        a.removal_committed_and_reported,
                    ))
                })
                .transpose()?,
            revision: v.claims.revision,
            claims,
            releases,
            now: v.now,
        })
    }
    fn parts(&self) -> LiveParts<'_> {
        let registry = RegistryValue::parts_from(&self.claims, &self.releases);
        LiveParts {
            snapshot: self.snapshot.view(),
            desired: self.prepared.as_ref().map(|p| p.1.view()),
            claims: registry.claims,
            releases: registry.releases,
        }
    }
    fn view<'a>(&'a self, p: &'a LiveParts<'a>, claims: &'a ClaimRegistry<'a>) -> Live<'a> {
        Live {
            caller: Caller {
                uid: self.uid,
                user_id: self.user,
                package_name: &self.package,
                signer_sha256: self.signer,
                shared_uid: self.shared,
            },
            environment: Environment {
                active_user_id: self.active_user,
                user_enabled: self.enabled,
                locked: self.locked,
                topology: Topology {
                    revision: self.topology_revision,
                    displays: &self.displays,
                },
            },
            outputs: &self.outputs,
            children: &self.children,
            snapshot: &p.snapshot,
            prepared: self
                .prepared
                .as_ref()
                .zip(p.desired.as_ref())
                .map(|(v, f)| PreparedGeometry {
                    key: v.0,
                    desired: f,
                    origins: &v.2,
                    seams: &v.3,
                }),
            applied: self.applied.as_ref().map(|v| AppliedGeometry {
                key: v.0,
                reported_sequence: v.1,
                origins: &v.2,
                seams: &v.3,
                removal_committed_and_reported: v.4,
            }),
            claims,
            now: self.now,
        }
    }
}
struct WindowValue {
    id: i32,
    lifetime: u64,
    channel: u64,
    client: u64,
    destination: Endpoint,
    tag: Option<Tag>,
    lineage: Option<(u32, Box<[u32]>)>,
    transform: Transform,
    crop: Rect,
    region: Box<[Rect]>,
    stock: StockState,
    drop: bool,
}
impl WindowValue {
    fn view(&self) -> Window<'_> {
        Window {
            identity: WindowIdentity {
                window_id: self.id,
                window_lifetime_key: self.lifetime,
                channel_key: self.channel,
                client_window_key: self.client,
                destination: self.destination,
                tag: self.tag,
                lineage: self.lineage.as_ref().map(|v| Lineage {
                    source_layer_id: v.0,
                    mirror_roots: &v.1,
                }),
            },
            transform: self.transform,
            crop: self.crop,
            region: &self.region,
            stock: self.stock,
            external_desktop_drop_all: self.drop,
        }
    }
}
struct StructuralValue {
    id: i32,
    lifetime: u64,
    destination: Endpoint,
    tag: Option<Tag>,
    lineage: Option<(u32, Box<[u32]>)>,
    transform: Transform,
    crop: Rect,
    region: Box<[Rect]>,
    stock: StockState,
    snapshot_can_receive_input: bool,
    has_input_token: bool,
    has_client_token: bool,
    drop: bool,
}
impl StructuralValue {
    fn view(&self) -> StructuralRow<'_> {
        StructuralRow {
            identity: StructuralIdentity {
                window_id: self.id, lifetime_key: self.lifetime, destination: self.destination,
                tag: self.tag, lineage: self.lineage.as_ref().map(|v|
                    Lineage { source_layer_id: v.0, mirror_roots: &v.1 }),
            },
            transform: self.transform, crop: self.crop, region: &self.region, stock: self.stock,
            snapshot_can_receive_input: self.snapshot_can_receive_input,
            has_input_token: self.has_input_token, has_client_token: self.has_client_token,
            external_desktop_drop_all: self.drop,
        }
    }
}
struct BatchValue {
    sequence: i64,
    at: i64,
    complete: bool,
    windows: Vec<WindowValue>,
    structurals: Vec<StructuralValue>,
}
impl BatchValue {
    fn copy(v: &Batch<'_>, b: &mut Budget) -> Result<Self, Refusal> {
        if v.windows.len().checked_add(v.structurals.len()).is_none_or(|n| n > MAX_BINDINGS) {
            return Err(Refusal::Overflow);
        }
        b.charge(size_of::<Self>() + v.windows.len() * size_of::<WindowValue>()
            + v.structurals.len() * size_of::<StructuralValue>())?;
        let mut windows = Vec::new();
        windows
            .try_reserve_exact(v.windows.len())
            .map_err(|_| Refusal::Overflow)?;
        let mut rects = 0usize;
        for w in v.windows {
            rects = rects
                .checked_add(w.region.len())
                .filter(|n| *n <= MAX_RECTS)
                .ok_or(Refusal::Overflow)?;
            windows.push(WindowValue {
                id: w.identity.window_id,
                lifetime: w.identity.window_lifetime_key,
                channel: w.identity.channel_key,
                client: w.identity.client_window_key,
                destination: w.identity.destination,
                tag: w.identity.tag,
                lineage: w
                    .identity
                    .lineage
                    .map(|l| Ok((l.source_layer_id, b.copy(l.mirror_roots, MAX_MIRROR_ROOTS)?)))
                    .transpose()?,
                transform: w.transform,
                crop: w.crop,
                region: b.copy(w.region, MAX_RECTS_PER_WINDOW)?,
                stock: w.stock,
                drop: w.external_desktop_drop_all,
            });
        }
        let mut structurals = Vec::new();
        structurals.try_reserve_exact(v.structurals.len()).map_err(|_| Refusal::Overflow)?;
        for r in v.structurals {
            rects = rects.checked_add(r.region.len()).filter(|n| *n <= MAX_RECTS).ok_or(Refusal::Overflow)?;
            structurals.push(StructuralValue {
                id: r.identity.window_id, lifetime: r.identity.lifetime_key,
                destination: r.identity.destination, tag: r.identity.tag,
                lineage: r.identity.lineage.map(|l| Ok((l.source_layer_id,
                    b.copy(l.mirror_roots, MAX_MIRROR_ROOTS)?))).transpose()?,
                transform: r.transform, crop: r.crop, region: b.copy(r.region, MAX_RECTS_PER_WINDOW)?,
                stock: r.stock, snapshot_can_receive_input: r.snapshot_can_receive_input,
                has_input_token: r.has_input_token, has_client_token: r.has_client_token,
                drop: r.external_desktop_drop_all,
            });
        }
        Ok(Self {
            sequence: v.sequence,
            at: v.observed_at,
            complete: v.complete,
            windows,
            structurals,
        })
    }
}

struct Resolver<'a> {
    intents: &'a [(u64, Intent<'a>)],
    stages: &'a [(u64, Stage<'a>)],
    lives: &'a [(u64, Live<'a>)],
    batches: &'a [(u64, Batch<'a>)],
    registries: &'a [(u64, ClaimRegistry<'a>)],
}
impl<'a> Views<'a> for Resolver<'a> {
    fn intent(&self, key: u64) -> Option<&'a Intent<'a>> {
        self.intents.iter().find(|r| r.0 == key).map(|r| &r.1)
    }
    fn intent_key(&self, v: &Intent<'_>) -> Option<u64> {
        self.intents.iter().find(|r| std::ptr::eq(&r.1, v)).map(|r| r.0)
    }
    fn stage(&self, key: u64) -> Option<&'a Stage<'a>> {
        self.stages.iter().find(|r| r.0 == key).map(|r| &r.1)
    }
    fn live(&self, key: u64) -> Option<CapturedLive<'a>> {
        self.lives
            .iter()
            .find(|r| r.0 == key)
            .map(|r| CapturedLive {
                outputs: r.1.outputs,
                children: r.1.children,
                claims: r.1.claims,
            })
    }
    fn batch(&self, key: u64) -> Option<&'a Batch<'a>> {
        self.batches.iter().find(|r| r.0 == key).map(|r| &r.1)
    }
    fn stage_key(&self, v: &Stage<'_>) -> Option<u64> {
        self.stages
            .iter()
            .find(|r| std::ptr::eq(&r.1, v))
            .map(|r| r.0)
    }
    fn live_key(&self, o: &[Output], c: &[Child]) -> Option<u64> {
        self.lives
            .iter()
            .find(|r| std::ptr::eq(r.1.outputs, o) && std::ptr::eq(r.1.children, c))
            .map(|r| r.0)
    }
    fn claims_key(&self, v: &ClaimRegistry<'_>) -> Option<Slot> {
        self.lives
            .iter()
            .find(|r| std::ptr::eq(r.1.claims, v))
            .map(|r| Slot::Live(r.0))
            .or_else(|| self.registries.iter().find(|r| std::ptr::eq(&r.1, v))
                .map(|r| Slot::Registry(r.0)))
    }
    fn registry(&self, key: u64) -> Option<&'a ClaimRegistry<'a>> {
        self.registries.iter().find(|r| r.0 == key).map(|r| &r.1)
    }
    fn batch_key(&self, v: &Batch<'_>) -> Option<u64> {
        self.batches
            .iter()
            .find(|r| std::ptr::eq(&r.1, v))
            .map(|r| r.0)
    }
}

pub enum Operation<'a> {
    Admit(&'a Intent<'a>, &'a IntentObservation<'a>),
    Renew(u64, &'a Intent<'a>, &'a IntentObservation<'a>),
    IntentPlan(u64, &'a IntentObservation<'a>),
    Seal(u64, &'a Stage<'a>, &'a Batch<'a>),
    Stage(&'a Stage<'a>),
    Observe(StageKey, &'a Batch<'a>),
    Progress,
    Reconcile,
    Revoke(i64),
    Retire(u64, &'a RetirementObservation<'a>),
    Route(WindowIdentity<'a>),
}
pub struct Outcome {
    pub presentations: Vec<Presentation>, // readback ONLY, no persistent authority
    pub intent: Option<u64>,
    pub phase: Phase,
    pub active: Option<StageKey>,
    pub pending: Option<StageKey>,
    pub transition: Option<Transition>,
    pub refusal: Option<Refusal>,
    pub route: Option<Route>,
    pub revoked: bool,
}
pub struct Owner {
    saved: Checkpoint,
    next: u64,
    intents: Vec<(u64, IntentValue, usize)>,
    stages: Vec<(u64, StageValue, usize)>,
    lives: Vec<(u64, LiveValue, usize)>,
    batches: Vec<(u64, BatchValue, usize)>,
    registries: Vec<(u64, RegistryValue, usize)>,
}
impl Owner {
    pub fn new() -> Self {
        Self {
            saved: Checkpoint::default(),
            next: 1,
            intents: Vec::new(),
            stages: Vec::new(),
            lives: Vec::new(),
            batches: Vec::new(),
            registries: Vec::new(),
        }
    }
    // A native issuer can burn/retain rows before a call reaches the core.
    // Read back the ACTUAL accepted registry, including after a refusal or
    // revocation; never pretend every native-prepared row was checkpointed.
    // No allocation, new slot, authority, Live or state transition occurs.
    pub fn claim_inventory(&self, keys: &mut [u64]) -> Result<(u64, usize), Refusal> {
        let (revision, claims) = match self.saved.claims_slot() {
            None => return Ok((0, 0)),
            Some(Slot::Live(key)) => self.lives.iter().find(|r| r.0 == key)
                .map(|r| (r.1.revision, r.1.claims.as_slice())).ok_or(Refusal::Invalid)?,
            Some(Slot::Registry(key)) => self.registries.iter().find(|r| r.0 == key)
                .map(|r| (r.1.revision, r.1.claims.as_slice())).ok_or(Refusal::Invalid)?,
            _ => return Err(Refusal::Invalid),
        };
        if keys.len() < claims.len() { return Err(Refusal::Overflow); }
        for (out, claim) in keys.iter_mut().zip(claims) { *out = claim.key; }
        Ok((revision, claims.len()))
    }
    fn key(&mut self) -> Result<u64, Refusal> {
        let k = self.next;
        self.next = k.checked_add(1).ok_or(Refusal::Overflow)?;
        Ok(k)
    }
    fn prune(&mut self) {
        self.intents.retain(|r| self.saved.retained_slots().any(|s| s == Slot::Intent(r.0)));
        self.stages
            .retain(|r| self.saved.retained_slots().any(|s| s == Slot::Stage(r.0)));
        self.lives
            .retain(|r| self.saved.retained_slots().any(|s| s == Slot::Live(r.0)));
        self.batches
            .retain(|r| self.saved.retained_slots().any(|s| s == Slot::Batch(r.0)));
        self.registries
            .retain(|r| self.saved.retained_slots().any(|s| s == Slot::Registry(r.0)));
    }
    pub fn call(
        &mut self,
        operation: Operation<'_>,
        authority: &dyn AuthorityView,
        live: &Live<'_>,
    ) -> Result<Outcome, Refusal> {
        if let Operation::Admit(intent, observation) = operation {
            return self.admit(intent, authority, observation);
        }
        if let Operation::Renew(handle, intent, observation) = operation {
            return self.renew(handle, intent, authority, observation);
        }
        if let Operation::Revoke(generation) = &operation {
            return self.revoke(*generation);
        }
        self.prune();
        let used = self
            .stages
            .iter()
            .map(|r| r.2)
            .chain(self.lives.iter().map(|r| r.2))
            .chain(self.batches.iter().map(|r| r.2))
            .chain(self.intents.iter().map(|r| r.2))
            .chain(self.registries.iter().map(|r| r.2))
            .sum();
        let mut budget = Budget(used);
        let incoming = if matches!(operation, Operation::Seal(..)) { 3 } else { 2 };
        if self.stages.len() + self.lives.len() + self.batches.len() + self.intents.len()
            + self.registries.len() + incoming > MAX_SLOTS {
            return Err(Refusal::Overflow);
        }
        let start = budget.0;
        let copied_live = LiveValue::copy(live, &mut budget)?;
        let live_bytes = budget.0 - start;
        let new_live = self.key()?;
        let mut new_stage = None;
        let mut new_batch = None;
        // Copy every incoming owner BEFORE changing the retained machine state.
        let stage = if let Operation::Stage(s) | Operation::Seal(_, s, _) = &operation {
            let n = budget.0;
            let v = StageValue::copy(s, &mut budget)?;
            Some((self.key()?, v, budget.0 - n))
        } else {
            None
        };
        let batch = if let Operation::Observe(_, b) | Operation::Seal(_, _, b) = &operation {
            let n = budget.0;
            let v = BatchValue::copy(b, &mut budget)?;
            Some((self.key()?, v, budget.0 - n))
        } else {
            None
        };
        self.lives.push((new_live, copied_live, live_bytes));
        if let Some(v) = stage {
            new_stage = Some(v.0);
            self.stages.push(v);
        }
        if let Some(v) = batch {
            new_batch = Some(v.0);
            self.batches.push(v);
        }
        self.evaluate(
            operation,
            Some(authority),
            Some(new_live),
            new_stage,
            new_batch,
            None,
        )
    }

    /// No Live, SF children or claim registry is required or synthesized here.
    pub fn admit(&mut self, intent: &Intent<'_>, authority: &dyn AuthorityView,
            observation: &IntentObservation<'_>) -> Result<Outcome, Refusal> {
        self.copy_intent(None, intent, authority, observation)
    }

    pub fn renew(&mut self, handle: u64, intent: &Intent<'_>, authority: &dyn AuthorityView,
            observation: &IntentObservation<'_>) -> Result<Outcome, Refusal> {
        self.copy_intent(Some(handle), intent, authority, observation)
    }

    fn copy_intent(&mut self, handle: Option<u64>, intent: &Intent<'_>, authority: &dyn AuthorityView,
            observation: &IntentObservation<'_>) -> Result<Outcome, Refusal> {
        self.prune();
        if self.stages.len() + self.lives.len() + self.batches.len() + self.intents.len()
            + self.registries.len() + 1 > MAX_SLOTS {
            return Err(Refusal::Overflow);
        }
        let mut budget = Budget(self.stages.iter().map(|r| r.2)
            .chain(self.lives.iter().map(|r| r.2)).chain(self.batches.iter().map(|r| r.2))
            .chain(self.intents.iter().map(|r| r.2)).chain(self.registries.iter().map(|r| r.2)).sum());
        let start = budget.0;
        let copied = IntentValue::copy(intent, &mut budget)?;
        let key = self.key()?;
        self.intents.push((key, copied, budget.0 - start));
        let operation = match handle {
            Some(handle) => Operation::Renew(handle, intent, observation),
            None => Operation::Admit(intent, observation),
        };
        self.evaluate(operation, Some(authority), None, None, None, Some(key))
    }

    pub fn intent_plan(&mut self, handle: u64, authority: &dyn AuthorityView,
            observation: &IntentObservation<'_>) -> Result<Outcome, Refusal> {
        self.prune();
        self.evaluate(Operation::IntentPlan(handle, observation), Some(authority),
            None, None, None, None)
    }

    /// Explicit native revocation cannot depend on a fresh Live witness, an
    /// incoming slot, or copied-value budget. Reborrow ONLY retained owners and
    /// invoke the existing core method; even a lost producer can close its scope.
    pub fn revoke(&mut self, generation: i64) -> Result<Outcome, Refusal> {
        self.prune();
        self.evaluate(Operation::Revoke(generation), None, None, None, None, None)
    }

    pub fn retire(&mut self, registry: &ClaimRegistry<'_>, observed: &RetirementObservation<'_>)
            -> Result<Outcome, Refusal> {
        self.prune();
        if self.stages.len() + self.lives.len() + self.batches.len() + self.intents.len()
            + self.registries.len() + 1 > MAX_SLOTS { return Err(Refusal::Overflow); }
        let mut budget = Budget(self.stages.iter().map(|r| r.2)
            .chain(self.lives.iter().map(|r| r.2)).chain(self.batches.iter().map(|r| r.2))
            .chain(self.intents.iter().map(|r| r.2)).chain(self.registries.iter().map(|r| r.2)).sum());
        let start = budget.0;
        let copied = RegistryValue::copy(registry, &mut budget)?;
        let key = self.key()?;
        self.registries.push((key, copied, budget.0 - start));
        self.evaluate(Operation::Retire(key, observed), None, None, None, None, None)
    }

    fn evaluate(
        &mut self,
        operation: Operation<'_>,
        authority: Option<&dyn AuthorityView>,
        new_live: Option<u64>,
        new_stage: Option<u64>,
        new_batch: Option<u64>,
        new_intent: Option<u64>,
    ) -> Result<Outcome, Refusal> {
        let result = (|| {
            let ip: Vec<_> = self.intents.iter().map(|r| r.1.parts()).collect();
            let iv: Vec<_> = self.intents.iter().zip(&ip).map(|(r,p)| (r.0,r.1.view(p))).collect();
            let sp: Vec<_> = self.stages.iter().map(|r| r.1.parts()).collect();
            let sv: Vec<_> = self
                .stages
                .iter()
                .zip(&sp)
                .map(|(r, p)| (r.0, r.1.view(p)))
                .collect();
            let lp: Vec<_> = self.lives.iter().map(|r| r.1.parts()).collect();
            let registries: Vec<_> = self
                .lives
                .iter()
                .zip(&lp)
                .map(|(r, p)| ClaimRegistry {
                    revision: r.1.revision,
                    rows: &p.claims,
                    releases: &p.releases,
                })
                .collect();
            let lv: Vec<_> = self
                .lives
                .iter()
                .zip(&lp)
                .zip(&registries)
                .map(|((r, p), c)| (r.0, r.1.view(p, c)))
                .collect();
            let rp: Vec<_> = self.registries.iter().map(|r| r.1.parts()).collect();
            let rv: Vec<_> = self.registries.iter().zip(&rp)
                .map(|(r, p)| (r.0, r.1.view(p))).collect();
            let bw: Vec<Vec<_>> = self
                .batches
                .iter()
                .map(|r| r.1.windows.iter().map(WindowValue::view).collect())
                .collect();
            let bs: Vec<Vec<_>> = self.batches.iter()
                .map(|r| r.1.structurals.iter().map(StructuralValue::view).collect()).collect();
            let bv: Vec<_> = self
                .batches
                .iter()
                .zip(&bw)
                .zip(&bs)
                .map(|((r, w), s)| {
                    (
                        r.0,
                        Batch {
                            sequence: r.1.sequence,
                            observed_at: r.1.at,
                            complete: r.1.complete,
                            windows: w,
                            structurals: s,
                        },
                    )
                })
                .collect();
            let views = Resolver {
                intents: &iv,
                stages: &sv,
                lives: &lv,
                batches: &bv,
                registries: &rv,
            };
            let mut machine = self.saved.restore(&views)?;
            let current = new_live.and_then(|key| lv.iter().find(|r| r.0 == key).map(|r| &r.1));
            let mut outcome = Outcome {
                presentations: Vec::new(),
                intent: None,
                phase: Phase::Empty,
                active: None,
                pending: None,
                transition: None,
                refusal: None,
                route: None,
                revoked: false,
            };
            let operation_result = match operation {
                Operation::IntentPlan(handle, observation) => {
                    match machine.intent_plan(handle, authority.ok_or(Refusal::Invalid)?, observation) {
                        Ok(plan) => {
                            outcome.presentations.try_reserve_exact(MAX_PRESENTATIONS)
                                .map_err(|_| Refusal::Overflow)?;
                            for value in plan.presentations() {
                                if outcome.presentations.len() == MAX_PRESENTATIONS { return Err(Refusal::Overflow); }
                                outcome.presentations.push(value);
                            }
                            Ok(())
                        }
                        Err(error) => Err(error),
                    }
                }
                Operation::Admit(_, observation) => machine.admit_intent(
                    views.intent(new_intent.ok_or(Refusal::Invalid)?).ok_or(Refusal::Invalid)?,
                    authority.ok_or(Refusal::Invalid)?, observation).map(|_| ()),
                Operation::Renew(handle, _, observation) => machine.renew_intent(handle,
                    views.intent(new_intent.ok_or(Refusal::Invalid)?).ok_or(Refusal::Invalid)?,
                    authority.ok_or(Refusal::Invalid)?, observation),
                Operation::Seal(handle, _, _) => machine.seal_input_epoch(handle,
                    views.stage(new_stage.ok_or(Refusal::Invalid)?).ok_or(Refusal::Invalid)?,
                    authority.ok_or(Refusal::Invalid)?, current.ok_or(Refusal::Invalid)?,
                    views.batch(new_batch.ok_or(Refusal::Invalid)?).ok_or(Refusal::Invalid)?),
                Operation::Stage(_) => machine.stage(
                    views
                        .stage(new_stage.ok_or(Refusal::Invalid)?)
                        .ok_or(Refusal::Invalid)?,
                    authority.ok_or(Refusal::Invalid)?,
                    current.ok_or(Refusal::Invalid)?,
                ),
                Operation::Observe(k, _) => machine
                    .observe(
                        k,
                        views
                            .batch(new_batch.ok_or(Refusal::Invalid)?)
                            .ok_or(Refusal::Invalid)?,
                        authority.ok_or(Refusal::Invalid)?,
                        current.ok_or(Refusal::Invalid)?,
                    )
                    .map(|t| outcome.transition = Some(t)),
                Operation::Progress => machine
                    .progress(
                        authority.ok_or(Refusal::Invalid)?,
                        current.ok_or(Refusal::Invalid)?,
                    )
                    .map(|t| outcome.transition = Some(t)),
                Operation::Reconcile => machine.reconcile(
                    authority.ok_or(Refusal::Invalid)?,
                    current.ok_or(Refusal::Invalid)?,
                ),
                Operation::Revoke(g) => {
                    outcome.revoked = machine.revoke(g);
                    Ok(())
                }
                Operation::Retire(key, observed) => machine.retire_claims(
                    views.registry(key).ok_or(Refusal::Invalid)?, observed),
                Operation::Route(id) => {
                    outcome.route = Some(machine.route(
                        &id,
                        authority.ok_or(Refusal::Invalid)?,
                        current.ok_or(Refusal::Invalid)?,
                    ));
                    Ok(())
                }
            };
            outcome.refusal = operation_result.err();
            outcome.phase = machine.phase();
            outcome.active = machine.active_key();
            outcome.pending = machine.pending_key();
            outcome.intent = machine.intent_handle();
            // Refusals can retire authority or advance the callback watermark.
            // They MUST checkpoint, never restore an older accepted snapshot.
            Ok((outcome, Checkpoint::capture(&machine, &views)?))
        })();
        let (outcome, saved) = result?;
        self.saved = saved;
        self.prune();
        Ok(outcome)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn structural_rows_copy_roots_regions_and_presence_without_borrowing() {
        let mut roots = [14,15];
        let mut region = [Rect { left: 1, top: 2, right: 3, bottom: 4 }];
        let endpoint = Endpoint { display_token: 7, incarnation: 8 };
        let rows = [StructuralRow {
            identity: StructuralIdentity { window_id: 9, lifetime_key: 10, destination: endpoint,
                tag: None, lineage: Some(Lineage { source_layer_id: 11, mirror_roots: &roots }) },
            transform: Transform([0.0;6]), crop: region[0], region: &region,
            stock: StockState { input_config: 1, drop_mode: 2, receiver_candidate: false },
            snapshot_can_receive_input: true, has_input_token: false, has_client_token: false,
            external_desktop_drop_all: true,
        }];
        let incoming = Batch { sequence: 12, observed_at: 13, complete: true, windows: &[], structurals: &rows };
        let saved = BatchValue::copy(&incoming,&mut Budget(0)).unwrap();
        roots[0] = 99;
        region[0].left = 99;
        assert_eq!((roots[0], region[0].left), (99, 99));
        let restored = saved.structurals[0].view();
        assert_eq!(restored.identity.lineage.unwrap().mirror_roots,&[14,15]);
        assert_eq!(restored.region[0].left,1);
        assert!(restored.snapshot_can_receive_input);
        assert!(!restored.has_input_token && !restored.has_client_token && !restored.stock.receiver_candidate);
    }

    #[test]
    fn structural_geometry_and_stable_claim_copy_are_separate() {
        let mut region = [Rect { left: 1, top: 2, right: 3, bottom: 4 }];
        let current = Snapshot { generation: 1, revision: 2,
            topology: Topology { revision: 3, displays: &[] }, tasks: &[] };
        let desired = Frame { generation: 1, base_revision: 2, topology_revision: 3,
            focused_display_token: 0, focused_token: 0, placements: &[], shell_regions: &[] };
        let sb = [StructuralBinding { claim_key: 4, presentation_key: 5, transform: Transform([0.0;6]),
            crop: region[0], region: &region, stock: StockState { input_config: 1, drop_mode: 2, receiver_candidate: false },
            snapshot_can_receive_input: true }];
        let incoming = Stage { key: StageKey { authority_generation: 1, atlas_revision: 2,
            geometry_revision: 3, epoch: 4 }, lease: Lease { generation: 1, uid: 5, user_id: 0 },
            expires_at: 20, current: &current, desired: &desired, origins: &[], replicas: &[],
            bindings: &[], structural_bindings: &sb, seams: &[] };
        let saved = StageValue::copy(&incoming,&mut Budget(0)).unwrap();
        region[0].left = 99;
        assert_eq!(region[0].left, 99);
        let parts = saved.parts();
        let restored = saved.view(&parts);
        assert_eq!(restored.structural_bindings[0].region[0].left,1);
        let claim = Claim { key: 4, authority_generation: 1, kind: ClaimKind::Structural(StructuralClaim {
            lifetime_key: 6, window_id: 7, source_layer_id: 8,
            destination: Endpoint { display_token: 9, incarnation: 10 }, root_claim_key: 11 }) };
        assert_eq!(OwnedClaim::copy(claim,&mut Budget(0)).unwrap().view(),claim);
    }

    #[test]
    fn copied_value_budget_refuses_before_any_large_allocation() {
        let mut budget = Budget(COPY_CAP - 1);
        assert_eq!(budget.copy(&[1u32], 1), Err(Refusal::Overflow));
        assert_eq!(budget.0, COPY_CAP - 1);
        assert_eq!(budget.charge(usize::MAX), Err(Refusal::Overflow));
        assert_eq!(budget.0, COPY_CAP - 1);
        assert_eq!(Budget(0).copy(&[1u32], 0), Err(Refusal::Overflow));
    }
}
