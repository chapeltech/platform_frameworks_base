//! Private staged-atlas validation, NOT an input adapter or another layout policy.
//!
//! C++ must own immutable value tables, registry identities, locks and the full
//! onWindowInfosChanged batch. Registry keys below are OS-issued non-recycled
//! identities, never pointers, Binder handles or APK-supplied integers. `Live`
//! must be freshly resolved from the real authority/WM/SF registries. A root tag
//! alone is not authority. No decision clears stock input/security state.
//!
//! This core neither submits transactions nor implements clipping, cancellation,
//! event stamping, lock publication or completion. Native activation additionally
//! needs those real owners and compositor commit/reporting acknowledgement.
//! Validation uses bounded quadratic scans rather than hidden allocation. Native
//! owners must measure worst-case latency and index their immutable hot-path
//! tables; these host controls are not dispatcher-lock/latency qualification.
use crate::authority::Caller;
use crate::layout::Rect;
use crate::native_authority::{Authority, Environment, Lease};
use crate::native_frame::{
    self, Display, Frame, Snapshot, Topology, MAX_DISPLAYS, MAX_SHELL_REGIONS,
};
use crate::native_presentations::{GeometryPlan, Presentation, ViewportOrigin, MAX_PRESENTATIONS};
use crate::MAX_TASKS;

/// Private owning-adapter bookkeeping; no serialized/public checkpoint format.
pub mod storage;
mod intent;
pub use intent::{Intent, IntentObservation};

/// Read-only, call-borrowed authority supplied by a trusted native owner.
///
/// Implementations must observe the existing exact lease and fresh OS identity,
/// clock and topology; this interface neither issues nor renews a lease. A WMS
/// adapter must resolve its own live claim, never deserialize an APK assertion
/// or borrow an authority pointer across a process boundary. No view is retained
/// by the machine. The existing broker authority delegates its unchanged checks.
pub trait AuthorityView {
    fn allowed(&self, caller: &Caller<'_>, active_user: i32) -> bool;
    fn owns(&self, caller: &Caller<'_>, generation: i64, now: i64) -> bool;
    /// Existing authority covers [now, expires_at), without treating a future
    /// deadline as an observed current time or issuing/renewing any lease.
    /// Implementations must recheck live identity/ownership at the actual clock
    /// and prove the bound from their existing exact lease, not caller values.
    fn covers_until(&self, caller: &Caller<'_>, generation: i64, now: i64, expires_at: i64) -> bool;
    fn topology(&self) -> Option<Topology<'_>>;
}

impl AuthorityView for Authority<'_> {
    fn allowed(&self, caller: &Caller<'_>, active_user: i32) -> bool {
        Authority::allowed(self, caller, active_user)
    }

    fn owns(&self, caller: &Caller<'_>, generation: i64, now: i64) -> bool {
        Authority::owns(self, caller, generation, now)
    }

    fn covers_until(&self, caller: &Caller<'_>, generation: i64, now: i64, expires_at: i64) -> bool {
        now >= 0 && expires_at > now
            && Authority::owns(self, caller, generation, now)
            && Authority::owns(self, caller, generation, expires_at - 1)
    }

    fn topology(&self) -> Option<Topology<'_>> {
        Authority::topology(self)
    }
}

pub const MAX_CHILDREN_PER_TASK: usize = 256;
pub const MAX_BINDINGS: usize = 8192;
pub const MAX_RECTS_PER_WINDOW: usize = 1024;
pub const MAX_RECTS: usize = 32768;
pub const MAX_MIRROR_ROOTS: usize = 50;
// Actual frameworks/native/libs/input/android/os/InputConfig.aidl:36.
// A refusal guard only; neither this bit nor scalar facts issue ownership.
const NO_INPUT_CHANNEL: u32 = 1 << 0;
/// Combined current AND historical roots/windows, never a per-generation limit.
/// Fits one maximum-size active table; a disjoint full successor must backpressure
/// until trusted lifetime releases free slots. Native per-stream epoch/tail
/// storage is a separate, still-unimplemented bounded real-owner requirement.
pub const MAX_CLAIMS: usize = MAX_BINDINGS + MAX_PRESENTATIONS;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StageKey {
    pub authority_generation: i64,
    pub atlas_revision: i64,
    pub geometry_revision: i64,
    /// FUTURE OS-owned monotonic, nonrecycled stage epoch, including across
    /// leases. No such allocator is implemented/qualified here. Frame has no
    /// serial; per-frame LayerDisplay serials and client request IDs reset and
    /// MUST NOT be used as this producer. Native process/restart/incarnation
    /// fencing and binding the exact LayerFrame object plus its per-display
    /// serial to this epoch remain real-adapter requirements. No wire key/API
    /// assignment or persistence guarantee is introduced by this value type.
    pub epoch: i64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Endpoint {
    pub display_token: i64,
    pub incarnation: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Output {
    pub display: Display,
    pub incarnation: u64,
    /// Actual OS rotation in quarter turns, not inferred from atlas placement.
    pub rotation: u8,
}

impl Output {
    fn endpoint(self) -> Endpoint {
        Endpoint {
            display_token: self.display.token,
            incarnation: self.incarnation,
        }
    }
}

/// Exact current full-batch participation, supplied by the native roster owner.
/// A child absent from that batch is still a live WMS object, not retired.
/// Emitted token-bearing nonreceivers are deliberately unsupported here; they
/// must not be disguised as absent children or both-null structural SF rows.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChildParticipation {
    Receiver,
    NoExportedRow,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Child {
    pub task_token: i64,
    pub child_key: u64,
    pub source_layer_id: u32,
    pub channel_key: u64,
    pub client_window_key: u64,
    pub participation: ChildParticipation,
}

/// All children of all tracked Tasks, not just the subset named by a request.
#[derive(Clone, Copy)]
pub struct Live<'a> {
    pub caller: Caller<'a>,
    pub environment: Environment<'a>,
    pub outputs: &'a [Output],
    pub children: &'a [Child],
    /// Independent fresh native observation, never Stage.current echoed back.
    pub snapshot: &'a Snapshot<'a>,
    pub prepared: Option<PreparedGeometry<'a>>,
    pub applied: Option<AppliedGeometry<'a>>,
    pub claims: &'a ClaimRegistry<'a>,
    pub now: i64,
}

/// Native WMS resolution of a reserved successor, not proof it was applied.
#[derive(Clone, Copy)]
pub struct PreparedGeometry<'a> {
    pub key: StageKey,
    pub desired: &'a Frame<'a>,
    pub origins: &'a [ViewportOrigin],
    pub seams: &'a [Seam],
}

/// Independently published actual geometry key plus its full-report fence.
/// Snapshot/placements and final SF fields are also checked; this is not a
/// compositor/WM completion acknowledgement or a self-certified client tag.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AppliedGeometry<'a> {
    pub key: StageKey,
    pub reported_sequence: i64,
    pub origins: &'a [ViewportOrigin],
    pub seams: &'a [Seam],
    /// Removal-only fence from the real commit+reported owners. An empty enable
    /// transaction need not emit another full WindowInfos batch. This is NOT a
    /// substitute snapshot, client ACK or physical-scanout/drawing proof.
    pub removal_committed_and_reported: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RootClaim<'a> {
    pub lifetime_key: u64,
    pub owned_root_id: u32,
    pub source: Endpoint,
    pub destination: Endpoint,
    pub mirror_roots: &'a [u32],
}

/// Stable ownership, deliberately NOT tied to one geometry/presentation epoch.
/// Retagging/movement may reuse this exact lifetime; recreation must register a
/// new lifetime. Channel/client tokens alone never establish this identity.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WindowClaim {
    pub lifetime_key: u64,
    pub window_id: i32,
    pub source_layer_id: u32,
    pub channel_key: u64,
    pub client_window_key: u64,
    pub destination: Endpoint,
    pub root_claim_key: u64,
}

/// Stable OS-issued identity of a compositor-verified non-receiver descendant.
/// No geometry, synthetic channel/client IDs or scalar-fact authority is stored.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StructuralClaim {
    pub lifetime_key: u64,
    pub window_id: i32,
    pub source_layer_id: u32,
    pub destination: Endpoint,
    pub root_claim_key: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ClaimKind<'a> {
    Root(RootClaim<'a>),
    Window(WindowClaim),
    Structural(StructuralClaim),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Claim<'a> {
    /// Monotonic non-recycled native ledger key, not a pointer or a layer ID.
    pub key: u64,
    pub authority_generation: i64,
    pub kind: ClaimKind<'a>,
}

/// Trusted native evidence contract, not evidence this pure core can collect.
/// Object death is mandatory for a lifetime release, NOT for normal retagging.
/// ALL epochs referencing it must have no reintroducing submissions, queued
/// events or release tails. Timeout/empty report/cancel-request/ACK is not proof.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ReleaseProof<'a> {
    pub claim: Claim<'a>,
    pub object_retired: bool,
    pub committed_removal_fence: u64,
    pub reported_sequence: i64,
    pub all_referencing_submissions_fenced: bool,
    pub all_epoch_streams_queues_tails_drained: bool,
}

impl ReleaseProof<'_> {
    fn retires(&self, claim: &Claim<'_>, reported_sequence: i64) -> bool {
        self.claim == *claim && self.object_retired && self.committed_removal_fence != 0
            && self.reported_sequence == reported_sequence
            && self.all_referencing_submissions_fenced
            && self.all_epoch_streams_queues_tails_drained
    }
}

/// Sorted by unique Claim.key. Retain active, pending, superseded and retired
/// ownership together. Omission requires an exact release proof in this update;
/// no TTL, generation rollover or successor can evict claims to admit work.
pub struct ClaimRegistry<'a> {
    pub revision: u64,
    pub rows: &'a [Claim<'a>],
    pub releases: &'a [ReleaseProof<'a>],
}

/// Call-only, private native observations, NOT a Live/authority or an issuer.
/// The native owner must classify the WHOLE complete v6 publication using
/// retained nonresource lifetime identities, never recycled numeric window IDs.
/// Publication/removal/destruction/transport facts are independently joined by
/// that owner; no scalar here can be supplied by an APK.
pub struct RetirementObservation<'a> {
    pub reported_sequence: i64,
    pub publication_serial: u64,
    pub main_thread_pass: u64,
    pub complete: bool,
    /// Sorted unique keys of retained claims present in that publication.
    pub present_claim_keys: &'a [u64],
}

#[derive(Clone, Copy, Debug, PartialEq)]
/// `(a*x + b*y + tx, c*x + d*y + ty)` as `[a,b,c,d,tx,ty]`.
pub struct Transform(pub [f32; 6]);

impl Transform {
    fn valid(self) -> bool {
        let [a, b, c, d, _, _] = self.0;
        self.0.iter().all(|v| v.is_finite())
            && f64::from(a) * f64::from(d) != f64::from(b) * f64::from(c)
    }
}

/// Copied stock facts, excluding ONLY independently owned ExternalDesktop drop state.
/// Never derive these by subtracting a flag from merged DROP_ALL. They do not
/// describe event-universal dispatch eligibility: the native adapter must still
/// enforce Android's actual per-event selection, obscuration, modal, connection,
/// focus and ancestor checks at every selection/enqueue/dispatch boundary.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StockState {
    pub input_config: u32,
    pub drop_mode: u32,
    /// Conservative static candidate, NOT permission to receive an event. True
    /// requires a genuine retained receiver and independently captured absence
    /// of unconditional stock input blocks. SF visibility/canReceiveInput alone
    /// cannot establish this. False may conservatively exclude a live receiver;
    /// structural/non-receiver rows always use false.
    pub receiver_candidate: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Replica<'a> {
    pub presentation_key: u64,
    pub geometry: Presentation,
    pub source: Endpoint,
    pub destination: Endpoint,
    pub mirror_roots: &'a [u32],
    pub root_claim_key: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Binding<'a> {
    pub child_key: u64,
    pub presentation_key: u64,
    /// Real resolved SF transform/final crop/region, not client authority.
    pub transform: Transform,
    pub crop: Rect,
    pub region: &'a [Rect],
    pub stock: StockState,
}

/// Geometry-scoped copied compositor evidence, NOT a stable lifetime claim.
/// snapshot_can_receive_input is SF visibility-like, NOT receiver eligibility.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StructuralBinding<'a> {
    pub claim_key: u64,
    pub presentation_key: u64,
    pub transform: Transform,
    pub crop: Rect,
    pub region: &'a [Rect],
    pub stock: StockState,
    pub snapshot_can_receive_input: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Seam {
    pub source: Endpoint,
    pub destination: Endpoint,
    pub edge: Edge,
    /// Half-open atlas-pixel interval on this edge; no neighbor is inferred.
    pub start: i32,
    pub end: i32,
}

pub struct Stage<'a> {
    pub key: StageKey,
    pub lease: Lease,
    pub expires_at: i64,
    pub current: &'a Snapshot<'a>,
    pub desired: &'a Frame<'a>,
    pub origins: &'a [ViewportOrigin],
    pub replicas: &'a [Replica<'a>],
    pub bindings: &'a [Binding<'a>],
    pub structural_bindings: &'a [StructuralBinding<'a>],
    pub seams: &'a [Seam],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Tag {
    pub stage: StageKey,
    pub presentation_key: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Lineage<'a> {
    pub source_layer_id: u32,
    pub mirror_roots: &'a [u32],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WindowIdentity<'a> {
    /// Observed actual SF WindowInfo.id; never predicted from source/root IDs.
    pub window_id: i32,
    pub window_lifetime_key: u64,
    pub channel_key: u64,
    pub client_window_key: u64,
    pub destination: Endpoint,
    pub tag: Option<Tag>,
    pub lineage: Option<Lineage<'a>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window<'a> {
    pub identity: WindowIdentity<'a>,
    pub transform: Transform,
    pub crop: Rect,
    pub region: &'a [Rect],
    pub stock: StockState,
    pub external_desktop_drop_all: bool,
}

/// Separate typed identity: a structural row can never supply a receiver token.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StructuralIdentity<'a> {
    pub window_id: i32,
    pub lifetime_key: u64,
    pub destination: Endpoint,
    pub tag: Option<Tag>,
    pub lineage: Option<Lineage<'a>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StructuralRow<'a> {
    pub identity: StructuralIdentity<'a>,
    pub transform: Transform,
    pub crop: Rect,
    pub region: &'a [Rect],
    pub stock: StockState,
    pub snapshot_can_receive_input: bool,
    pub has_input_token: bool,
    pub has_client_token: bool,
    pub external_desktop_drop_all: bool,
}

pub struct Batch<'a> {
    /// Strictly increasing native callback sequence, not client input/vsync.
    pub sequence: i64,
    pub observed_at: i64,
    /// Only the native full-batch callback may assert this. Never accumulate
    /// per-display fragments or infer an unseen coalesced intermediate batch.
    pub complete: bool,
    pub windows: &'a [Window<'a>],
    pub structurals: &'a [StructuralRow<'a>],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refusal {
    Invalid,
    Overflow,
    Stale,
    Revoked,
    Incomplete,
    Ambiguous,
    Foreign,
    NotDropped,
    NotEnabled,
    Recreated,
    GeometryChanged,
    ClaimsChanged,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phase {
    Empty,
    PendingDropAll,
    PendingEnabled,
    Active,
    ActiveBlocked,
    Revoked,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Transition {
    /// Permission to remove ONLY separately tracked ExternalDesktop-owned drop state.
    EnableOwnedDrop(StageKey),
    Activated(StageKey),
    Refreshed(StageKey),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Route {
    OrdinaryUnclaimed,
    AdmittedBlocked,
    /// Valid stage candidate only. Never bypass native Android event checks.
    AdmittedValid,
}

struct Validated<'a> {
    stage: &'a Stage<'a>,
    outputs: &'a [Output],
    children: &'a [Child],
    staged_at: i64,
    // Zero for the unchanged legacy submit path. B0 is NOT a future-tagged B1.
    bootstrap_sequence: i64,
    intent_handle: u64,
}

struct Pending<'a> {
    validated: Validated<'a>,
    dropped: Option<&'a Batch<'a>>,
}

struct Active<'a> {
    validated: Validated<'a>,
    batch: &'a Batch<'a>,
    blocked: bool,
}

struct Candidate<'a> {
    key: StageKey,
    batch: &'a Batch<'a>,
}

/// No allocation or OS handle ownership. The adapter retains these immutable
/// value tables and serializes calls. Invalid replacements preserve readback of
/// the last successful frame; an admitted pending replacement blocks its routes.
pub struct StageMachine<'a> {
    intent: Option<intent::Admitted<'a>>,
    high_intent: u64,
    pending: Option<Pending<'a>>,
    active: Option<Active<'a>>,
    claims: Option<&'a ClaimRegistry<'a>>,
    high_claim_key: u64,
    high_root_lifetime: u64,
    high_window_like_lifetime: u64,
    retired_generation: i64,
    high_epoch: i64,
    // Actual Task/roster mismatch invalidates a sealed epoch irreversibly.
    // Ordinary callback blocking is transient; this watermark is not.
    invalidated_epoch: i64,
    last_batch: i64,
    processed_batch: i64,
    last_retirement: Option<(i64, u64, u64)>,
    candidate: Option<Candidate<'a>>,
    observed_geometry: Option<StageKey>,
    observed_snapshot_revision: i64,
    observed_snapshot_generation: i64,
}

fn outputs_valid_parts(environment: &Environment<'_>, outputs: &[Output]) -> bool {
    native_frame::validate_topology(&environment.topology)
        && outputs.len() == environment.topology.displays.len()
        && outputs.iter().enumerate().all(|(i, output)| {
            output.incarnation != 0
                && output.rotation < 4
                && environment.topology.displays.contains(&output.display)
                && !outputs[..i]
                    .iter()
                    .any(|old| old.display.token == output.display.token)
        })
}

fn authorized(authority: &dyn AuthorityView, live: &Live<'_>, lease: Lease) -> bool {
    authorized_parts(authority, &live.caller, &live.environment, live.outputs, live.now, lease)
}

fn authorized_parts(authority: &dyn AuthorityView, caller: &Caller<'_>,
        environment: &Environment<'_>, outputs: &[Output], now: i64, lease: Lease) -> bool {
    now >= 0
        && environment.user_enabled
        && !environment.locked
        && lease.uid == caller.uid
        && lease.user_id == environment.active_user_id
        && authority.allowed(caller, environment.active_user_id)
        && authority.owns(caller, lease.generation, now)
        && outputs_valid_parts(environment, outputs)
        && authority.topology().is_some_and(|topology| {
            topology.revision == environment.topology.revision
                && topology.displays.len() == outputs.len()
                && outputs
                    .iter()
                    .all(|o| topology.displays.contains(&o.display))
        })
}

fn roots_valid(roots: &[u32]) -> bool {
    !roots.is_empty()
        && roots.len() <= MAX_MIRROR_ROOTS
        && roots
            .iter()
            .enumerate()
            .all(|(i, root)| *root != u32::MAX && !roots[..i].contains(root))
}

fn identity_bounded(identity: &WindowIdentity<'_>) -> bool {
    identity.lineage.is_none_or(|lineage| {
        !lineage.mirror_roots.is_empty() && lineage.mirror_roots.len() <= MAX_MIRROR_ROOTS
    })
}

fn batch_bounded(batch: &Batch<'_>) -> Result<(), Refusal> {
    if batch.windows.len().checked_add(batch.structurals.len()).is_none_or(|n| n > MAX_BINDINGS) {
        return Err(Refusal::Overflow);
    }
    let mut rects = 0usize;
    for window in batch.windows {
        rects = rects
            .checked_add(window.region.len())
            .ok_or(Refusal::Overflow)?;
        if !identity_bounded(&window.identity)
            || window.region.len() > MAX_RECTS_PER_WINDOW
            || rects > MAX_RECTS
        {
            return Err(Refusal::Overflow);
        }
    }
    for row in batch.structurals {
        rects = rects.checked_add(row.region.len()).ok_or(Refusal::Overflow)?;
        if row.region.len() > MAX_RECTS_PER_WINDOW || rects > MAX_RECTS
            || row.identity.lineage.is_some_and(|l| !roots_valid(l.mirror_roots)) {
            return Err(Refusal::Overflow);
        }
    }
    Ok(())
}

fn snapshot_same(a: &Snapshot<'_>, b: &Snapshot<'_>) -> bool {
    a.generation == b.generation
        && a.revision == b.revision
        && a.topology.revision == b.topology.revision
        && a.topology.displays == b.topology.displays
        && a.tasks == b.tasks
}

fn frame_same(a: &Frame<'_>, b: &Frame<'_>) -> bool {
    a.generation == b.generation
        && a.base_revision == b.base_revision
        && a.topology_revision == b.topology_revision
        && a.focused_display_token == b.focused_display_token
        && a.focused_token == b.focused_token
        && a.placements == b.placements
        && a.shell_regions == b.shell_regions
}

impl Claim<'_> {
    /// Window and structural descendants share the SAME native SourceLifetimes
    /// allocator/history. Kind changes never create a second lifetime domain.
    fn window_like_lifetime(&self) -> Option<u64> {
        match self.kind {
            ClaimKind::Window(row) => Some(row.lifetime_key),
            ClaimKind::Structural(row) => Some(row.lifetime_key),
            ClaimKind::Root(_) => None,
        }
    }
    fn claims(&self, identity: &WindowIdentity<'_>) -> bool {
        match self.kind {
            ClaimKind::Root(root) => identity
                .lineage
                .is_some_and(|lineage| lineage.mirror_roots.contains(&root.owned_root_id)),
            ClaimKind::Structural(row) => {
                identity.window_lifetime_key == row.lifetime_key
                    || (identity.window_id == row.window_id && identity.destination == row.destination)
            }
            ClaimKind::Window(window) => {
                identity.window_lifetime_key == window.lifetime_key
                    || (identity.window_id == window.window_id
                        && identity.destination == window.destination)
            }
        }
    }
    fn claims_structural(&self, identity: &StructuralIdentity<'_>) -> bool {
        match self.kind {
            ClaimKind::Root(root) => identity.lineage
                .is_some_and(|l| l.mirror_roots.contains(&root.owned_root_id)),
            ClaimKind::Structural(row) => identity.lifetime_key == row.lifetime_key
                || (identity.window_id == row.window_id && identity.destination == row.destination),
            // A receiver cannot be reclassified as structural to escape ownership.
            ClaimKind::Window(row) => identity.lifetime_key == row.lifetime_key
                || (identity.window_id == row.window_id && identity.destination == row.destination),
        }
    }
}

impl ClaimRegistry<'_> {
    /// Private native issuer's structural check only. Reuse the SAME complete
    /// registry predicate; this supplies no authority, Live, stage or activation.
    pub fn validate_ownership_rows(&self) -> Result<(), Refusal> {
        self.valid()
    }

    fn find(&self, key: u64) -> Option<&Claim<'_>> {
        self.rows
            .binary_search_by_key(&key, |c| c.key)
            .ok()
            .map(|i| &self.rows[i])
    }

    fn claims(&self, identity: &WindowIdentity<'_>) -> bool {
        self.rows.iter().any(|claim| claim.claims(identity))
    }

    fn root_matches(&self, replica: &Replica<'_>, generation: i64) -> bool {
        self.find(replica.root_claim_key).is_some_and(|claim| {
            claim.authority_generation == generation
                && matches!(claim.kind, ClaimKind::Root(root)
                if root.source == replica.source && root.destination == replica.destination
                    && root.mirror_roots == replica.mirror_roots)
        })
    }

    fn window_matches(
        &self,
        identity: &WindowIdentity<'_>,
        replica: &Replica<'_>,
        generation: i64,
    ) -> bool {
        self.rows.iter().any(|claim| claim.authority_generation == generation
            && matches!(claim.kind, ClaimKind::Window(window)
                if window.lifetime_key == identity.window_lifetime_key && window.window_id == identity.window_id
                    && window.channel_key == identity.channel_key && window.client_window_key == identity.client_window_key
                    && window.destination == identity.destination && window.root_claim_key == replica.root_claim_key
                    && identity.lineage.is_some_and(|l| l.source_layer_id == window.source_layer_id)))
    }

    fn valid(&self) -> Result<(), Refusal> {
        if self.rows.len() > MAX_CLAIMS || self.releases.len() > MAX_CLAIMS {
            return Err(Refusal::Overflow);
        }
        if self.revision == 0 {
            return Err(Refusal::ClaimsChanged);
        }
        for (i, claim) in self.rows.iter().enumerate() {
            if claim.key == 0
                || claim.authority_generation <= 0
                || (i > 0 && self.rows[i - 1].key >= claim.key)
            {
                return Err(Refusal::ClaimsChanged);
            }
            match claim.kind {
                ClaimKind::Root(root) => {
                    if root.lifetime_key == 0
                        || root.owned_root_id == u32::MAX
                        || !roots_valid(root.mirror_roots)
                        || !root.mirror_roots.contains(&root.owned_root_id)
                        || root.source.display_token <= 0
                        || root.source.incarnation == 0
                        || root.destination.display_token <= 0
                        || root.destination.incarnation == 0
                        || self.rows[..i].iter().any(|old| {
                            matches!(old.kind,
                            ClaimKind::Root(r) if r.lifetime_key == root.lifetime_key
                                || r.owned_root_id == root.owned_root_id)
                        })
                    {
                        return Err(Refusal::ClaimsChanged);
                    }
                }
                ClaimKind::Structural(row) => {
                    let Some(root) = self.find(row.root_claim_key) else {
                        return Err(Refusal::ClaimsChanged);
                    };
                    if row.lifetime_key == 0 || row.window_id == -1
                        || row.source_layer_id == u32::MAX
                        || root.authority_generation != claim.authority_generation
                        || !matches!(root.kind, ClaimKind::Root(r) if r.destination == row.destination)
                        || self.rows[..i].iter().any(|old| old.window_like_lifetime() == Some(row.lifetime_key))
                    { return Err(Refusal::ClaimsChanged); }
                }
                ClaimKind::Window(window) => {
                    let Some(root) = self.find(window.root_claim_key) else {
                        return Err(Refusal::ClaimsChanged);
                    };
                    if window.lifetime_key == 0
                        || window.window_id == -1
                        || window.source_layer_id == u32::MAX
                        || window.channel_key == 0
                        || window.client_window_key == 0
                        || root.authority_generation != claim.authority_generation
                        || !matches!(root.kind, ClaimKind::Root(r) if r.destination == window.destination)
                        || self.rows[..i].iter().any(|old| {
                            old.window_like_lifetime() == Some(window.lifetime_key)
                        })
                    {
                        return Err(Refusal::ClaimsChanged);
                    }
                }
            }
        }
        if self
            .releases
            .iter()
            .enumerate()
            .any(|(i, p)| i > 0 && self.releases[i - 1].claim.key >= p.claim.key)
        {
            return Err(Refusal::ClaimsChanged);
        }
        Ok(())
    }
}

fn output(outputs: &[Output], endpoint: Endpoint) -> Option<&Output> {
    outputs.iter().find(|o| o.endpoint() == endpoint)
}

fn seam_valid(seam: Seam, origins: &[ViewportOrigin], outputs: &[Output]) -> bool {
    let Some(from) = output(outputs, seam.source) else {
        return false;
    };
    let Some(to) = output(outputs, seam.destination) else {
        return false;
    };
    let from_origin = origins
        .iter()
        .find(|o| o.display_token == from.display.token);
    let to_origin = origins
        .iter()
        .find(|o| o.display_token == to.display.token);
    let (Some(a), Some(b)) = (from_origin, to_origin) else {
        return false;
    };
    // GeometryPlan has bounded these sums. i64 also protects malformed values.
    let ax = i64::from(a.x);
    let ay = i64::from(a.y);
    let bx = i64::from(b.x);
    let by = i64::from(b.y);
    let aw = i64::from(from.display.bounds.right) - i64::from(from.display.bounds.left);
    let ah = i64::from(from.display.bounds.bottom) - i64::from(from.display.bounds.top);
    let bw = i64::from(to.display.bounds.right) - i64::from(to.display.bounds.left);
    let bh = i64::from(to.display.bounds.bottom) - i64::from(to.display.bounds.top);
    let (adjacent, low, high) = match seam.edge {
        Edge::Left => (ax == bx + bw, ay.max(by), (ay + ah).min(by + bh)),
        Edge::Right => (ax + aw == bx, ay.max(by), (ay + ah).min(by + bh)),
        Edge::Top => (ay == by + bh, ax.max(bx), (ax + aw).min(bx + bw)),
        Edge::Bottom => (ay + ah == by, ax.max(bx), (ax + aw).min(bx + bw)),
    };
    seam.source != seam.destination
        && adjacent
        && seam.start < seam.end
        && i64::from(seam.start) >= low
        && i64::from(seam.end) <= high
}

fn validate(
    stage: &Stage<'_>,
    authority: &dyn AuthorityView,
    live: &Live<'_>,
    admitted: Option<&intent::Admitted<'_>>,
) -> Result<(), Refusal> {
    let key = stage.key;
    if !authorized(authority, live, stage.lease)
        || key.authority_generation != stage.lease.generation
        || stage.expires_at <= live.now
    {
        return Err(Refusal::Revoked);
    }
    if key.atlas_revision < 0 || key.geometry_revision < 0 || key.epoch <= 0 {
        return Err(Refusal::Invalid);
    }
    let prepared = live.prepared.as_ref().ok_or(Refusal::GeometryChanged)?;
    if stage.desired.placements.len() > MAX_TASKS
        || prepared.desired.placements.len() > MAX_TASKS
        || stage.desired.shell_regions.len() > MAX_SHELL_REGIONS
        || prepared.desired.shell_regions.len() > MAX_SHELL_REGIONS
        || stage.origins.len() > MAX_DISPLAYS
        || prepared.origins.len() > MAX_DISPLAYS
        || stage.seams.len() > MAX_PRESENTATIONS
        || prepared.seams.len() > MAX_PRESENTATIONS
    {
        return Err(Refusal::Overflow);
    }
    if !native_frame::validate_snapshot(live.snapshot)
        || (admitted.is_none() && !snapshot_same(stage.current, live.snapshot))
        || prepared.key != stage.key
        || !frame_same(prepared.desired, stage.desired)
        || prepared.origins != stage.origins
        || prepared.seams != stage.seams
    {
        return Err(Refusal::GeometryChanged);
    }
    if stage.current.topology.revision != live.environment.topology.revision
        || stage.current.topology.displays.len() != live.outputs.len()
        || !live
            .outputs
            .iter()
            .all(|o| stage.current.topology.displays.contains(&o.display))
        || stage.current.generation != key.authority_generation
        || key.geometry_revision < stage.current.revision
    {
        return Err(Refusal::Stale);
    }
    let plan = if let Some(admitted) = admitted {
        admitted.validate_epoch(stage, live)?;
        admitted.plan()
    } else {
        GeometryPlan::validate(stage.current, stage.desired, stage.origins)
            .map_err(|_| Refusal::Invalid)?
    };
    if live.children.len() > MAX_BINDINGS
        || stage.bindings.len().checked_add(stage.structural_bindings.len()).is_none_or(|n| n > MAX_BINDINGS)
        || stage.replicas.len() > MAX_PRESENTATIONS
        || stage.seams.len() > MAX_PRESENTATIONS
    {
        return Err(Refusal::Overflow);
    }
    for (i, child) in live.children.iter().enumerate() {
        if child.child_key == 0
            || child.client_window_key == 0
            || child.source_layer_id == u32::MAX
            || (child.participation == ChildParticipation::Receiver
                && (child.channel_key == 0 || child.source_layer_id == 0))
            || !stage
                .current
                .tasks
                .iter()
                .any(|t| t.token == child.task_token)
            || live.children[..i].iter().any(|other| {
                other.child_key == child.child_key
                    || (child.source_layer_id != 0 && other.source_layer_id == child.source_layer_id)
            })
            || (i > 0 && live.children[i - 1].child_key >= child.child_key)
        {
            return Err(Refusal::Invalid);
        }
        if live
            .children
            .iter()
            .filter(|c| c.task_token == child.task_token)
            .count()
            > MAX_CHILDREN_PER_TASK
        {
            return Err(Refusal::Overflow);
        }
    }
    if plan.presentations().count() != stage.replicas.len() {
        return Err(Refusal::Incomplete);
    }
    let mut expected_bindings = 0usize;
    for (i, replica) in stage.replicas.iter().enumerate() {
        if replica.presentation_key == 0
            || !roots_valid(replica.mirror_roots)
            || replica.source.display_token != replica.geometry.owning_display_token
            || replica.destination.display_token != replica.geometry.destination_display_token
            || output(live.outputs, replica.source).is_none()
            || output(live.outputs, replica.destination).is_none()
            || !live.claims.root_matches(replica, key.authority_generation)
            || !plan.presentations().any(|p| p == replica.geometry)
            || stage.replicas[..i].iter().any(|old| {
                old.presentation_key == replica.presentation_key || old.geometry == replica.geometry
            })
        {
            return Err(Refusal::Foreign);
        }
        expected_bindings = expected_bindings
            .checked_add(
                live.children
                    .iter()
                    .filter(|c| c.task_token == replica.geometry.task_token
                        && c.participation == ChildParticipation::Receiver)
                    .count(),
            )
            .ok_or(Refusal::Overflow)?;
        if expected_bindings > MAX_BINDINGS {
            return Err(Refusal::Overflow);
        }
    }
    if expected_bindings != stage.bindings.len() {
        return Err(Refusal::Incomplete);
    }
    let mut rects = 0usize;
    // Budget all rows before traversing even one variable-length region.
    for binding in stage.bindings {
        rects = rects
            .checked_add(binding.region.len())
            .ok_or(Refusal::Overflow)?;
        if binding.region.len() > MAX_RECTS_PER_WINDOW || rects > MAX_RECTS {
            return Err(Refusal::Overflow);
        }
    }
    for (i, binding) in stage.bindings.iter().enumerate() {
        let child = live
            .children
            .iter()
            .find(|c| c.child_key == binding.child_key)
            .ok_or(Refusal::Foreign)?;
        let replica = stage
            .replicas
            .iter()
            .find(|p| p.presentation_key == binding.presentation_key)
            .ok_or(Refusal::Foreign)?;
        if child.participation != ChildParticipation::Receiver
            || child.task_token != replica.geometry.task_token
            || !binding.transform.valid()
            || !replica.geometry.destination.contains(binding.crop)
            || binding
                .region
                .iter()
                .enumerate()
                .any(|(i, r)| !binding.crop.contains(*r) || binding.region[..i].contains(r))
            || stage.bindings[..i].iter().any(|old| {
                old.child_key == binding.child_key
                    && old.presentation_key == binding.presentation_key
            })
        {
            return Err(Refusal::Invalid);
        }
    }
    for (i, binding) in stage.structural_bindings.iter().enumerate() {
        rects = rects.checked_add(binding.region.len()).ok_or(Refusal::Overflow)?;
        if binding.region.len() > MAX_RECTS_PER_WINDOW || rects > MAX_RECTS {
            return Err(Refusal::Overflow);
        }
        let claim = live.claims.find(binding.claim_key).ok_or(Refusal::Foreign)?;
        let ClaimKind::Structural(row) = claim.kind else { return Err(Refusal::Foreign); };
        let replica = stage.replicas.iter()
            .find(|r| r.presentation_key == binding.presentation_key).ok_or(Refusal::Foreign)?;
        if claim.authority_generation != key.authority_generation
            || row.root_claim_key != replica.root_claim_key || row.destination != replica.destination
            || binding.stock.receiver_candidate || binding.stock.input_config & NO_INPUT_CHANNEL == 0
            || !binding.transform.0.iter().all(|x| x.is_finite())
            || binding.crop.left > binding.crop.right || binding.crop.top > binding.crop.bottom
            || binding.region.iter().enumerate().any(|(j, r)| !binding.crop.contains(*r)
                || binding.region[..j].contains(r))
            || stage.structural_bindings[..i].iter().any(|b|
                b.claim_key == binding.claim_key && b.presentation_key == binding.presentation_key)
        { return Err(Refusal::Foreign); }
    }
    // Every still-owned structural descendant of a current root is expected.
    // Omitting a binding cannot turn a missing descendant into an ordinary row.
    for claim in live.claims.rows.iter().filter(|_| admitted.is_none()) {
        if claim.authority_generation != key.authority_generation { continue; }
        if let ClaimKind::Structural(row) = claim.kind {
            if let Some(replica) = stage.replicas.iter().find(|r| r.root_claim_key == row.root_claim_key) {
                if stage.structural_bindings.iter().filter(|b|
                    b.claim_key == claim.key && b.presentation_key == replica.presentation_key).count() != 1 {
                    return Err(Refusal::Incomplete);
                }
            }
        }
    }
    for (i, seam) in stage.seams.iter().enumerate() {
        if !seam_valid(*seam, stage.origins, live.outputs)
            || stage.seams[..i].iter().any(|old| {
                old.source == seam.source
                    && old.edge == seam.edge
                    && old.start < seam.end
                    && seam.start < old.end
            })
        {
            return Err(Refusal::Invalid);
        }
    }
    Ok(())
}

impl Validated<'_> {
    fn authority_scope_live(&self, authority: &dyn AuthorityView, live: &Live<'_>) -> bool {
        authorized(authority, live, self.stage.lease)
            && live.now >= self.staged_at
            && self
                .outputs
                .iter()
                .all(|old| output(live.outputs, old.endpoint()).is_some())
    }

    fn authority_live(&self, authority: &dyn AuthorityView, live: &Live<'_>) -> bool {
        self.authority_scope_live(authority, live) && live.now < self.stage.expires_at
    }

    fn live(&self, authority: &dyn AuthorityView, live: &Live<'_>) -> Result<(), Refusal> {
        if !self.authority_live(authority, live) {
            return Err(Refusal::Revoked);
        }
        if self.outputs.len() != live.outputs.len()
            || !self.outputs.iter().all(|old| live.outputs.contains(old))
            || self.children != live.children
            || !live.applied.is_some_and(|actual| {
                actual.key == self.stage.key
                    && actual.origins == self.stage.origins
                    && actual.seams == self.stage.seams
            })
            || !native_frame::placements_match(live.snapshot, self.stage.desired)
            || !self.stage.replicas.iter().all(|r| {
                live.claims
                    .root_matches(r, self.stage.key.authority_generation)
            })
        {
            return Err(Refusal::GeometryChanged);
        }
        Ok(())
    }

    fn identity_matches(
        &self,
        child: &Child,
        replica: &Replica<'_>,
        identity: &WindowIdentity<'_>,
        bootstrap: bool,
    ) -> bool {
        identity.window_id != -1
            && identity.window_lifetime_key != 0
            && identity.channel_key == child.channel_key
            && identity.client_window_key == child.client_window_key
            && identity.destination == replica.destination
            && identity.tag == if bootstrap { None } else { Some(Tag {
                    stage: self.stage.key,
                    presentation_key: replica.presentation_key,
                }) }
            && identity.lineage
                == Some(Lineage {
                    source_layer_id: child.source_layer_id,
                    mirror_roots: replica.mirror_roots,
                })
    }

    fn binding_for_window(&self, identity: &WindowIdentity<'_>, bootstrap: bool) -> Option<&Binding<'_>> {
        let lineage = identity.lineage?;
        // Source IDs and presentation keys are unique in the validated tables.
        // Resolve once per row, never repeat a roster scan inside a BxW join.
        let child = self
            .children
            .iter()
            .find(|c| c.source_layer_id == lineage.source_layer_id)?;
        let replica = self
            .stage
            .replicas
            .iter()
            .find(|p| if bootstrap { p.destination == identity.destination && p.mirror_roots == lineage.mirror_roots }
                else { identity.tag.is_some_and(|tag| p.presentation_key == tag.presentation_key) })?;
        if !self.identity_matches(child, replica, identity, bootstrap) {
            return None;
        }
        self.stage.bindings.iter().find(|b| {
            b.child_key == child.child_key && b.presentation_key == replica.presentation_key
        })
    }

    fn structural_binding(&self, identity: &StructuralIdentity<'_>, claims: &ClaimRegistry<'_>, bootstrap: bool)
        -> Option<&StructuralBinding<'_>> {
        let lineage = identity.lineage?;
        let replica = self.stage.replicas.iter().find(|r| if bootstrap {
            r.destination == identity.destination && r.mirror_roots == lineage.mirror_roots
        } else { identity.tag.is_some_and(|tag| r.presentation_key == tag.presentation_key) })?;
        if (if bootstrap { identity.tag.is_some() } else { identity.tag.is_none_or(|tag| tag.stage != self.stage.key) })
            || identity.destination != replica.destination
            || lineage.mirror_roots != replica.mirror_roots { return None; }
        // A second owned root nested in this path is not this root's authority.
        let root = claims.find(replica.root_claim_key)?;
        let ClaimKind::Root(root) = root.kind else { return None; };
        if claims.rows.iter().any(|c| matches!(c.kind, ClaimKind::Root(r)
            if r.owned_root_id != root.owned_root_id && lineage.mirror_roots.contains(&r.owned_root_id))) {
            return None;
        }
        self.stage.structural_bindings.iter().find(|b| b.presentation_key == replica.presentation_key
            && claims.find(b.claim_key).is_some_and(|c| c.authority_generation == self.stage.key.authority_generation
                && matches!(c.kind, ClaimKind::Structural(row)
                    if row.lifetime_key == identity.lifetime_key && row.window_id == identity.window_id
                        && row.source_layer_id == lineage.source_layer_id && row.destination == identity.destination
                        && row.root_claim_key == replica.root_claim_key)))
    }

    fn join(
        &self,
        batch: &Batch<'_>,
        dropped: bool,
        previous: Option<&Batch<'_>>,
        claims: &ClaimRegistry<'_>,
        bootstrap: bool,
    ) -> Result<(), Refusal> {
        batch_bounded(batch)?;
        if !batch.complete {
            return Err(Refusal::Incomplete);
        }
        if batch.windows.len() > MAX_BINDINGS {
            return Err(Refusal::Overflow);
        }
        let mut rects = 0usize;
        for (i, window) in batch.windows.iter().enumerate() {
            rects = rects
                .checked_add(window.region.len())
                .ok_or(Refusal::Overflow)?;
            if window.region.len() > MAX_RECTS_PER_WINDOW
                || rects > MAX_RECTS
                || window
                    .identity
                    .lineage
                    .is_some_and(|l| !roots_valid(l.mirror_roots))
            {
                return Err(Refusal::Overflow);
            }
            if window.identity.window_id == -1
                || batch.structurals.iter().any(|r| r.identity.window_id == window.identity.window_id)
                || batch.windows[..i]
                    .iter()
                    .any(|old| old.identity.window_id == window.identity.window_id)
            {
                return Err(Refusal::Ambiguous);
            }
            if window.identity.tag.is_none() && !claims.claims(&window.identity) {
                continue;
            }
            let binding = self
                .binding_for_window(&window.identity, bootstrap)
                .ok_or(Refusal::Foreign)?;
            let replica = self
                .stage
                .replicas
                .iter()
                .find(|r| r.presentation_key == binding.presentation_key)
                .ok_or(Refusal::Foreign)?;
            if !claims.window_matches(
                &window.identity,
                replica,
                self.stage.key.authority_generation,
            ) {
                return Err(Refusal::Foreign);
            }
            if window.transform != binding.transform
                || window.crop != binding.crop
                || window.region != binding.region
                || window.stock != binding.stock
            {
                return Err(Refusal::Foreign);
            }
            if window.external_desktop_drop_all != dropped {
                return Err(if dropped {
                    Refusal::NotDropped
                } else {
                    Refusal::NotEnabled
                });
            }
            if previous
                .is_some_and(|old| !old.windows.iter().any(|w| w.identity == window.identity))
            {
                return Err(Refusal::Recreated);
            }
        }
        for (i, row) in batch.structurals.iter().enumerate() {
            if row.identity.window_id == -1 || batch.structurals[..i].iter()
                .any(|old| old.identity.window_id == row.identity.window_id) {
                return Err(Refusal::Ambiguous);
            }
            // This is a typed non-receiver representation, not NO_INPUT_CHANNEL
            // flag laundering. Even an unclaimed token-bearing row is invalid here.
            if row.has_input_token || row.has_client_token || row.stock.receiver_candidate
                || row.stock.input_config & NO_INPUT_CHANNEL == 0 {
                return Err(Refusal::Foreign);
            }
            if row.identity.tag.is_none() && !claims.rows.iter().any(|c| c.claims_structural(&row.identity)) {
                continue;
            }
            let binding = self.structural_binding(&row.identity, claims, bootstrap).ok_or(Refusal::Foreign)?;
            if row.transform != binding.transform || row.crop != binding.crop
                || row.region != binding.region || row.stock != binding.stock
                || row.snapshot_can_receive_input != binding.snapshot_can_receive_input {
                return Err(Refusal::Foreign);
            }
            if row.external_desktop_drop_all != dropped {
                return Err(if dropped { Refusal::NotDropped } else { Refusal::NotEnabled });
            }
            if previous.is_some_and(|old| !old.structurals.iter().any(|r| r.identity == row.identity)) {
                return Err(Refusal::Recreated);
            }
        }
        for binding in self.stage.structural_bindings {
            let count = batch.structurals.iter().filter(|r|
                self.structural_binding(&r.identity, claims, bootstrap).is_some_and(|b| core::ptr::eq(b, binding))).count();
            if count != 1 {
                return Err(if count == 0 { Refusal::Incomplete } else { Refusal::Ambiguous });
            }
        }
        for binding in self.stage.bindings {
            let child = self
                .children
                .iter()
                .find(|c| c.child_key == binding.child_key)
                .ok_or(Refusal::Foreign)?;
            let replica = self
                .stage
                .replicas
                .iter()
                .find(|p| p.presentation_key == binding.presentation_key)
                .ok_or(Refusal::Foreign)?;
            let count = batch
                .windows
                .iter()
                .filter(|w| self.identity_matches(child, replica, &w.identity, bootstrap))
                .count();
            if count != 1 {
                return Err(if count == 0 {
                    Refusal::Incomplete
                } else {
                    Refusal::Ambiguous
                });
            }
        }
        Ok(())
    }
}

impl Default for StageMachine<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> StageMachine<'a> {
    pub const fn new() -> Self {
        Self {
            intent: None,
            high_intent: 0,
            pending: None,
            active: None,
            claims: None,
            high_claim_key: 0,
            high_root_lifetime: 0,
            high_window_like_lifetime: 0,
            retired_generation: 0,
            high_epoch: 0,
            invalidated_epoch: 0,
            last_batch: 0,
            processed_batch: 0,
            last_retirement: None,
            candidate: None,
            observed_geometry: None,
            observed_snapshot_revision: -1,
            observed_snapshot_generation: 0,
        }
    }

    pub fn phase(&self) -> Phase {
        match (&self.pending, &self.active) {
            (Some(p), _) if p.dropped.is_some() => Phase::PendingEnabled,
            (Some(_), _) => Phase::PendingDropAll,
            (_, Some(a)) if a.blocked => Phase::ActiveBlocked,
            (_, Some(_)) => Phase::Active,
            _ if self.retired_generation > 0 => Phase::Revoked,
            _ => Phase::Empty,
        }
    }

    pub fn active_key(&self) -> Option<StageKey> {
        self.active.as_ref().map(|a| a.validated.stage.key)
    }

    pub fn pending_key(&self) -> Option<StageKey> {
        self.pending.as_ref().map(|p| p.validated.stage.key)
    }

    fn sync_claims(&mut self, live: &Live<'a>) -> Result<(), Refusal> {
        let next = live.claims;
        if let Some(old) = self.claims {
            if next.revision == old.revision {
                return if next.rows == old.rows && next.releases == old.releases {
                    Ok(())
                } else {
                    Err(Refusal::ClaimsChanged)
                };
            }
            if next.revision < old.revision {
                return Err(Refusal::ClaimsChanged);
            }
        }
        next.valid()?;
        if let Some(old) = self.claims {
            for claim in old.rows {
                if let Some(retained) = next.find(claim.key) {
                    if retained != claim {
                        return Err(Refusal::ClaimsChanged);
                    }
                    continue;
                }
                let proof = next
                    .releases
                    .binary_search_by_key(&claim.key, |p| p.claim.key)
                    .ok()
                    .map(|i| &next.releases[i])
                    .ok_or(Refusal::ClaimsChanged)?;
                let absent = self.candidate.as_ref().is_some_and(|candidate| {
                    candidate.batch.complete
                        && batch_bounded(candidate.batch).is_ok()
                        && proof.reported_sequence == candidate.batch.sequence
                        && !candidate
                            .batch
                            .windows
                            .iter()
                            .any(|w| claim.claims(&w.identity))
                        && !candidate.batch.structurals.iter().any(|r| claim.claims_structural(&r.identity))
                });
                if !proof.retires(claim, self.candidate.as_ref().map_or(0, |c| c.batch.sequence)) || !absent
                {
                    return Err(Refusal::ClaimsChanged);
                }
            }
            if next.releases.iter().any(|p| {
                old.find(p.claim.key) != Some(&p.claim) || next.find(p.claim.key).is_some()
            }) {
                return Err(Refusal::ClaimsChanged);
            }
        } else if !next.releases.is_empty() {
            return Err(Refusal::ClaimsChanged);
        }
        for claim in next.rows {
            if self.claims.is_some_and(|old| old.find(claim.key).is_some()) {
                continue;
            }
            if claim.key <= self.high_claim_key {
                return Err(Refusal::ClaimsChanged);
            }
            match claim.kind {
                ClaimKind::Root(root) if root.lifetime_key <= self.high_root_lifetime => {
                    return Err(Refusal::ClaimsChanged)
                }
                ClaimKind::Window(window) if window.lifetime_key <= self.high_window_like_lifetime => {
                    return Err(Refusal::ClaimsChanged)
                }
                ClaimKind::Structural(row) if row.lifetime_key <= self.high_window_like_lifetime => {
                    return Err(Refusal::ClaimsChanged)
                }
                _ => {}
            }
        }
        for claim in next.rows {
            self.high_claim_key = self.high_claim_key.max(claim.key);
            match claim.kind {
                ClaimKind::Root(root) => {
                    self.high_root_lifetime = self.high_root_lifetime.max(root.lifetime_key)
                }
                ClaimKind::Window(window) => {
                    self.high_window_like_lifetime = self.high_window_like_lifetime.max(window.lifetime_key)
                }
                ClaimKind::Structural(row) => {
                    self.high_window_like_lifetime = self.high_window_like_lifetime.max(row.lifetime_key)
                }
            }
        }
        self.claims = Some(next);
        Ok(())
    }

    /// Retire an exact historical cohort even after authority loss, without
    /// constructing a Live, granting input or claiming the lease is current.
    /// The native owner supplies independently observed destruction, removal
    /// and transport completion; mere absence is never sufficient.
    pub fn retire_claims(&mut self, next: &'a ClaimRegistry<'a>,
            observed: &RetirementObservation<'_>) -> Result<(), Refusal> {
        let old = self.claims.ok_or(Refusal::ClaimsChanged)?;
        if !observed.complete || observed.reported_sequence <= 0
            || observed.reported_sequence < self.last_batch.max(self.processed_batch)
            || observed.publication_serial == 0 || observed.main_thread_pass == 0
            || observed.present_claim_keys.len() > MAX_CLAIMS
            || self.last_retirement.is_some_and(|(sequence, serial, pass)|
                observed.reported_sequence < sequence || observed.publication_serial < serial
                    || observed.main_thread_pass < pass)
            || observed.present_claim_keys.iter().enumerate().any(|(i, key)|
                old.find(*key).is_none() || (i > 0 && observed.present_claim_keys[i-1] >= *key))
            || next.revision < old.revision || next.releases.is_empty()
        { return Err(Refusal::ClaimsChanged); }
        next.valid()?; // Includes atomic root/dependent and bounded sorted-table checks.
        if next.revision == old.revision {
            // A lost native completion may repeat the exact accepted update;
            // it cannot advance a watermark or create/replace an owned slot.
            return if next.rows == old.rows && next.releases == old.releases
                && self.last_retirement == Some((observed.reported_sequence,
                    observed.publication_serial, observed.main_thread_pass)) {
                Ok(())
            } else { Err(Refusal::ClaimsChanged) };
        }
        if next.rows.iter().any(|claim| old.find(claim.key) != Some(claim)) {
            return Err(Refusal::ClaimsChanged); // NEVER append, mutate or reissue a claim here.
        }
        let in_batch = |batch: &Batch<'_>, claim: &Claim<'_>|
            batch.windows.iter().any(|w| claim.claims(&w.identity))
                || batch.structurals.iter().any(|r| claim.claims_structural(&r.identity));
        let in_stage = |validated: &Validated<'_>, claim: &Claim<'_>| match claim.kind {
            ClaimKind::Root(_) => validated.stage.replicas.iter().any(|r| r.root_claim_key == claim.key),
            ClaimKind::Structural(_) => validated.stage.structural_bindings.iter().any(|b| b.claim_key == claim.key),
            // Before B1 the core retains no bootstrap row set. A matching
            // binding/child must remain pinned until that real B1 arrives.
            ClaimKind::Window(window) => validated.stage.bindings.iter().any(|binding|
                validated.stage.replicas.iter().any(|replica|
                    replica.presentation_key == binding.presentation_key
                        && replica.root_claim_key == window.root_claim_key)
                && validated.children.iter().any(|child| child.child_key == binding.child_key
                    && child.source_layer_id == window.source_layer_id
                    && child.channel_key == window.channel_key
                    && child.client_window_key == window.client_window_key)),
        };
        let mut removed = 0;
        for claim in old.rows {
            if next.find(claim.key).is_some() { continue; }
            removed += 1;
            if observed.present_claim_keys.binary_search(&claim.key).is_ok()
                || self.pending.as_ref().is_some_and(|p| match claim.kind {
                    ClaimKind::Window(_) => p.dropped.map_or_else(
                        || in_stage(&p.validated, claim), |batch| in_batch(batch, claim)),
                    _ => in_stage(&p.validated, claim),
                })
                || self.active.as_ref().is_some_and(|a| match claim.kind {
                    ClaimKind::Root(_) => in_stage(&a.validated, claim),
                    _ => in_batch(a.batch, claim),
                })
            { return Err(Refusal::ClaimsChanged); }
            let proof = next.releases.binary_search_by_key(&claim.key, |p| p.claim.key)
                .ok().map(|i| &next.releases[i]).ok_or(Refusal::ClaimsChanged)?;
            if !proof.retires(claim, observed.reported_sequence) { return Err(Refusal::ClaimsChanged); }
        }
        if removed != next.releases.len() || next.releases.iter().any(|p|
            old.find(p.claim.key) != Some(&p.claim) || next.find(p.claim.key).is_some())
        { return Err(Refusal::ClaimsChanged); }
        // Every predicate above precedes mutation. Keep all high-water marks,
        // generation and unrelated active/pending stages exactly as they were.
        // A still-referenced stage must first be genuinely closed/superseded;
        // a release proof never implicitly clears or renews that stage.
        if self.candidate.as_ref().is_some_and(|candidate| next.releases.iter().any(|p|
            candidate.batch.windows.iter().any(|w| p.claim.claims(&w.identity))
                || candidate.batch.structurals.iter().any(|r| p.claim.claims_structural(&r.identity)))) {
            self.candidate = None;
        }
        self.claims = Some(next);
        self.last_retirement = Some((observed.reported_sequence,
            observed.publication_serial, observed.main_thread_pass));
        Ok(())
    }

    fn sync_geometry(&mut self, live: &Live<'_>) -> Result<(), Refusal> {
        if !native_frame::validate_snapshot(live.snapshot) {
            return Err(Refusal::GeometryChanged);
        }
        if live.snapshot.generation < self.observed_snapshot_generation
            || (live.snapshot.generation == self.observed_snapshot_generation
                && live.snapshot.revision < self.observed_snapshot_revision)
        {
            return Err(Refusal::Stale);
        }
        // Fresh-before WM observations have a watermark even when no APPLIED
        // witness is published yet. A stale base cannot be laundered by None.
        self.observed_snapshot_generation = live.snapshot.generation;
        self.observed_snapshot_revision = live.snapshot.revision;
        let Some(actual) = live.applied else {
            return Ok(());
        };
        let key = actual.key;
        if live.snapshot.generation != key.authority_generation
            || key.authority_generation <= 0
            || key.epoch <= 0
            || key.atlas_revision < 0
            || key.geometry_revision < 0
            || actual.reported_sequence <= 0
        {
            return Err(Refusal::GeometryChanged);
        }
        if self.observed_geometry.is_some_and(|old| {
            key.authority_generation < old.authority_generation
                || (key.authority_generation == old.authority_generation
                    && (key.atlas_revision < old.atlas_revision
                        || key.geometry_revision < old.geometry_revision
                        || key.epoch < old.epoch))
        }) {
            return Err(Refusal::Stale);
        }
        self.observed_geometry = Some(key);
        Ok(())
    }

    pub fn stage(
        &mut self,
        stage: &'a Stage<'a>,
        authority: &dyn AuthorityView,
        live: &Live<'a>,
    ) -> Result<(), Refusal> {
        // Fresh authority/incarnation loss closes the old generation even when
        // a proposed successor is invalid; ordinary geometry change does not.
        match self.reconcile(authority, live) {
            Err(Refusal::GeometryChanged) | Ok(()) => {}
            Err(error) => return Err(error),
        }
        validate(stage, authority, live, None)?;
        if stage.key.authority_generation <= self.retired_generation {
            return Err(Refusal::Revoked);
        }
        let old = self
            .pending
            .as_ref()
            .map(|p| p.validated.stage.key)
            .or(self.active_key());
        if stage.key.epoch <= self.high_epoch
            || old.is_some_and(|old| {
                old.authority_generation != stage.key.authority_generation
                    || stage.key.atlas_revision < old.atlas_revision
                    || stage.key.geometry_revision < old.geometry_revision
            })
        {
            return Err(Refusal::Stale);
        }
        self.high_epoch = stage.key.epoch;
        self.pending = Some(Pending {
            validated: Validated {
                stage,
                outputs: live.outputs,
                children: live.children,
                staged_at: live.now,
                bootstrap_sequence: 0,
                intent_handle: 0,
            },
            dropped: None,
        });
        Ok(())
    }

    /// Retiring a generation is terminal. C++ must cancel its exact streams,
    /// discard stale queued events and consume release tails before recovery.
    /// No global touch cancellation or phone fallback is requested here.
    pub fn revoke(&mut self, generation: i64) -> bool {
        if self
            .pending_key()
            .or(self.active_key())
            .map(|key| key.authority_generation)
            .or_else(|| self.intent.as_ref().map(|i| i.value.lease.generation))
            != Some(generation)
        {
            return false;
        }
        self.pending = None;
        self.active = None;
        self.intent = None;
        self.retired_generation = self.retired_generation.max(generation);
        true
    }

    pub fn reconcile(
        &mut self,
        authority: &dyn AuthorityView,
        live: &Live<'a>,
    ) -> Result<(), Refusal> {
        if let Some(intent) = &self.intent {
            if !intent.authority_live(authority, &live.caller, &live.environment, live.outputs, live.now) {
                let generation = intent.value.lease.generation;
                self.revoke(generation);
                return Err(Refusal::Revoked);
            }
        }
        // Closing terminal authority/incarnation loss precedes every registry
        // or geometry error. Keep the last accepted ledger; bad replacement
        // evidence must never make a lost generation reusable later.
        let terminal = self
            .pending
            .as_ref()
            .map(|p| &p.validated)
            .or_else(|| self.active.as_ref().map(|a| &a.validated))
            .filter(|v| {
                // Explicit renewal invalidates the old epoch without erasing
                // successful readback. Its former deadline cannot retire the
                // renewed intent; genuine authority/output loss still does.
                let renewed = self.intent.as_ref().is_some_and(|intent| {
                    v.intent_handle == intent.serial
                        && v.stage.expires_at < intent.value.expires_at
                        && v.stage.key.epoch <= self.invalidated_epoch
                });
                if renewed { !v.authority_scope_live(authority, live) }
                else { !v.authority_live(authority, live) }
            })
            .map(|v| v.stage.key.authority_generation);
        if let Some(generation) = terminal {
            self.revoke(generation);
            return Err(Refusal::Revoked);
        }
        if let Err(error) = self.sync_claims(live) {
            if let Some(active) = self.active.as_mut() {
                active.blocked = true
            }
            return Err(error);
        }
        let geometry = self.sync_geometry(live);
        let validated = self
            .pending
            .as_ref()
            .map(|p| &p.validated)
            .or_else(|| self.active.as_ref().map(|a| &a.validated));
        let Some(validated) = validated else {
            return geometry;
        };
        if let Some(intent) = &self.intent {
            let status = if validated.intent_handle != intent.serial
                || validated.stage.key.epoch <= self.invalidated_epoch {
                Err(Refusal::GeometryChanged)
            } else { intent.validate_epoch(validated.stage, live) };
            if let Err(error) = status {
                self.invalidated_epoch = self.invalidated_epoch.max(validated.stage.key.epoch);
                // This sealed input epoch cannot recover just because a later
                // observation restores the old Task/minimum values. Keep the
                // intent/history, but require a fresh actual B0 and new epoch.
                self.pending = None;
                if let Some(active) = self.active.as_mut() { active.blocked = true; }
                return Err(error);
            }
        }
        let mut result = validated.live(authority, live);
        if result != Err(Refusal::Revoked) && geometry.is_err() {
            result = geometry
        }
        if result.is_ok()
            && self.pending.is_none()
            && self.active.as_ref().is_some_and(|active| {
                !live.applied.is_some_and(|actual| {
                    actual.reported_sequence == active.batch.sequence
                        || self
                            .candidate
                            .as_ref()
                            .is_some_and(|c| c.batch.sequence == actual.reported_sequence)
                })
            })
        {
            result = Err(Refusal::GeometryChanged)
        }
        if result == Err(Refusal::Revoked) {
            let generation = validated.stage.key.authority_generation;
            self.revoke(generation);
        } else if result == Err(Refusal::GeometryChanged) {
            if self.intent.is_some() {
                self.invalidated_epoch = self.invalidated_epoch.max(validated.stage.key.epoch);
                self.pending = None;
            }
            if let Some(active) = self.active.as_mut() {
                active.blocked = true;
            }
        }
        result
    }

    pub fn observe(
        &mut self,
        key: StageKey,
        batch: &'a Batch<'a>,
        authority: &dyn AuthorityView,
        live: &Live<'a>,
    ) -> Result<Transition, Refusal> {
        // This is the native callback sequence, including rejected callbacks
        // seen during a geometry mismatch. Never resurrect an older snapshot
        // when a later Live sample happens to match the previous geometry.
        let newer = batch.sequence > self.last_batch && batch.sequence > 0;
        if newer {
            self.last_batch = batch.sequence;
            self.candidate = Some(Candidate { key, batch });
            if let Some(active) = self.active.as_mut() {
                active.blocked = true;
            }
        }
        if !newer {
            self.reconcile(authority, live)?;
            return Err(Refusal::Stale);
        }
        self.progress(authority, live)
    }

    /// Native witness progress may arrive after the sole exact DROP callback.
    /// Reconsider only the newest retained immutable candidate, never an older
    /// sequence. Nonempty activation needs two distinct full batches; removal
    /// alone has its explicit one-batch plus native commit/report fence below.
    pub fn progress(
        &mut self,
        authority: &dyn AuthorityView,
        live: &Live<'a>,
    ) -> Result<Transition, Refusal> {
        self.reconcile(authority, live)?;
        let candidate = self.candidate.as_ref().ok_or(Refusal::Stale)?;
        let key = candidate.key;
        let batch = candidate.batch;
        batch_bounded(batch)?;
        if batch.sequence <= self.processed_batch {
            return Err(Refusal::Stale);
        }
        let validated = self
            .pending
            .as_ref()
            .map(|p| &p.validated)
            .or_else(|| self.active.as_ref().map(|a| &a.validated))
            .ok_or(Refusal::Stale)?;
        if batch.observed_at < validated.staged_at || batch.observed_at > live.now
            || batch.sequence <= validated.bootstrap_sequence {
            return Err(Refusal::Stale);
        }
        if live
            .applied
            .is_none_or(|actual| actual.reported_sequence != batch.sequence)
        {
            return Err(Refusal::GeometryChanged);
        }
        let claims = self.claims.ok_or(Refusal::ClaimsChanged)?;
        let Some(pending) = self.pending.as_ref() else {
            let active = self.active.as_mut().ok_or(Refusal::Stale)?;
            if key != active.validated.stage.key {
                return Err(Refusal::Stale);
            }
            active
                .validated
                .join(batch, false, Some(active.batch), claims, false)?;
            active.batch = batch;
            active.blocked = false;
            self.processed_batch = batch.sequence;
            return Ok(Transition::Refreshed(key));
        };
        if key != pending.validated.stage.key {
            return Err(Refusal::Stale);
        }
        pending
            .validated
            .join(batch, pending.dropped.is_none(), pending.dropped, claims, false)?;
        let removal_only = pending.validated.stage.replicas.is_empty()
            && pending.validated.stage.bindings.is_empty();
        if removal_only {
            if !live
                .applied
                .is_some_and(|actual| actual.removal_committed_and_reported)
            {
                return Err(Refusal::GeometryChanged);
            }
            let pending = self.pending.take().ok_or(Refusal::Stale)?;
            self.processed_batch = batch.sequence;
            self.active = Some(Active {
                validated: pending.validated,
                batch,
                blocked: false,
            });
            return Ok(Transition::Activated(key));
        }
        self.processed_batch = batch.sequence;
        if let Some(pending) = self.pending.as_mut().filter(|p| p.dropped.is_none()) {
            pending.dropped = Some(batch);
            return Ok(Transition::EnableOwnedDrop(key));
        }
        let pending = self.pending.take().ok_or(Refusal::Stale)?;
        self.active = Some(Active {
            validated: pending.validated,
            batch,
            blocked: false,
        });
        Ok(Transition::Activated(key))
    }

    /// Tagged/owned-but-unjoined rows are blocked, never treated as ordinary or
    /// rerouted to a phone. Native code must still recheck stock policy and stamp
    /// full per-stream identities at every queue/dispatch/focus boundary.
    pub fn route(
        &mut self,
        identity: &WindowIdentity<'_>,
        authority: &dyn AuthorityView,
        live: &Live<'a>,
    ) -> Route {
        let ready = self.reconcile(authority, live).is_ok();
        if !identity_bounded(identity) {
            return Route::AdmittedBlocked;
        }
        let claimed = identity.tag.is_some()
            || self.claims.is_some_and(|c| c.claims(identity))
            || (live.claims.rows.len() <= MAX_CLAIMS && live.claims.claims(identity));
        if !claimed {
            return Route::OrdinaryUnclaimed;
        }
        // A structural lifetime never becomes an app receiver, including a
        // malformed cross-kind replacement while its history remains owned.
        let structural = |c: &Claim<'_>| matches!(c.kind, ClaimKind::Structural(_)) && c.claims(identity);
        if self.claims.is_some_and(|c| c.rows.iter().any(structural))
            || (live.claims.rows.len() <= MAX_CLAIMS && live.claims.rows.iter().any(structural)) {
            return Route::AdmittedBlocked;
        }
        if !ready || self.pending.is_some() {
            return Route::AdmittedBlocked;
        }
        let valid = self.active.as_ref().is_some_and(|active| {
            !active.blocked
                && active.validated.binding_for_window(identity, false).is_some()
                && live
                    .applied
                    .is_some_and(|actual| actual.reported_sequence == active.batch.sequence)
                && active.batch.windows.iter().any(|w| {
                    w.identity == *identity
                        && w.stock.receiver_candidate
                        && !w.region.is_empty()
                        && !w.external_desktop_drop_all
                })
        });
        if valid {
            Route::AdmittedValid
        } else {
            Route::AdmittedBlocked
        }
    }
}
