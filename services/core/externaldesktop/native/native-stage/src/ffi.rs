//! PRIVATE C TCB boundary. Unsafe only borrows valid caller memory for this
//! synchronous call / transfers the opaque Box. No lifetime extension or JNI
//! object reference. AuthorityView is borrowed from a trusted existing producer;
//! this file has NO authority initialize/open/session path or global authority.
use super::owned::{Operation, Outcome, Owner};
#[cfg(test)]
mod intent_tests;
#[cfg(test)]
mod structural_tests {
    use super::*;
    fn span<T>(v: &[T]) -> Span<T> { Span { data: v.as_ptr(), len: v.len() } }
    #[test]
    fn static_receiver_candidate_preserves_stock_facts_and_strict_boolean_layout() {
        for candidate in [0, 1] {
            let parsed = stock(Stock { input_config: 0xf0f0, drop_mode: 2, candidate }).unwrap();
            assert_eq!((parsed.input_config, parsed.drop_mode), (0xf0f0, 2));
            assert_eq!(parsed.receiver_candidate, candidate == 1);
        }
        for candidate in [2, u8::MAX] {
            assert_eq!(stock(Stock { input_config: 0, drop_mode: 0, candidate }), Err(Refusal::Invalid));
        }
        assert_eq!(std::mem::offset_of!(Stock, candidate), 8);
        assert_eq!(std::mem::size_of::<Stock>(), 12);
    }
    #[test]
    fn child_participation_is_explicit_bounded_and_preserves_all_identities() {
        let mut raw = CChild { task: 7, child: 8, layer: 0, channel: 0, client: 9, participation: 1 };
        let parsed = child(&raw).unwrap();
        assert_eq!(parsed.participation, ChildParticipation::NoExportedRow);
        assert_eq!((parsed.task_token, parsed.child_key, parsed.source_layer_id,
            parsed.channel_key, parsed.client_window_key), (7,8,0,0,9));
        raw.channel = 10;
        assert_eq!(child(&raw).unwrap().channel_key, 10);
        raw.participation = 0;
        assert_eq!(child(&raw).unwrap().participation, ChildParticipation::Receiver);
        for unknown in [2, 3, u32::MAX] {
            raw.participation = unknown;
            assert_eq!(child(&raw), Err(Refusal::Invalid));
        }
        // C's same-build companion puts this explicit discriminator at40.
        assert_eq!(std::mem::offset_of!(CChild, participation), 40);
        assert_eq!(std::mem::size_of::<CChild>(), 48);
    }
    fn row() -> CStructural {
        CStructural {
            identity: CStructuralIdentity { id: 7, lifetime: 8,
                destination: End { token: 9, incarnation: 10 }, has_tag: 0,
                tag: Key::default(), presentation: 0, has_lineage: 0,
                source_layer: 11, roots: span(&[]) },
            transform: [0.0;6], crop: CRect::default(), region: span(&[]),
            stock: Stock { input_config: 1, drop_mode: 2, candidate: 0 },
            snapshot_can_receive_input: 1, has_input_token: 0, has_client_token: 0, external_desktop_drop: 1,
        }
    }
    #[test]
    fn structural_ffi_reads_distinct_identity_and_strict_booleans() {
        let rows = [row()];
        let batch = InputBatch { sequence: 12, observed_at: 13, complete: 1,
            windows: span(&[]), structurals: span(&rows) };
        unsafe { with_batch(&batch, |v| {
            assert!(v.windows.is_empty());
            assert_eq!(v.structurals[0].identity.lifetime_key,8);
            assert!(v.structurals[0].snapshot_can_receive_input);
            assert!(!v.structurals[0].has_input_token && !v.structurals[0].has_client_token);
            Ok(())
        }) }.unwrap();
        let rows = [CStructural { has_input_token: 2, ..row() }];
        let invalid = InputBatch { structurals: span(&rows), ..batch };
        assert_eq!(unsafe { with_batch(&invalid, |_| Ok(())) },Err(Refusal::Invalid));
    }
    #[test]
    fn structural_ffi_combined_limits_refuse_before_region_traversal() {
        let rows = vec![row();MAX_BINDINGS];
        let mut one = row();
        one.region = Span { data: std::ptr::null(), len: usize::MAX };
        let rows2 = [one];
        let invalid = InputBatch { sequence: 1, observed_at: 2, complete: 1,
            windows: span(&[]), structurals: span(&rows2) };
        assert_eq!(unsafe { with_batch(&invalid, |_| Ok(())) },Err(Refusal::Overflow));
        let receiver = CWindow { identity: Identity { id: 1,lifetime: 2,channel: 3,client: 4,
            destination: End { token: 5,incarnation: 6 },has_tag: 0,tag: Key::default(),presentation: 0,
            has_lineage: 0,source_layer: 7,roots: span(&[]) }, transform: [0.0;6],crop: CRect::default(),
            region: span(&[]),stock: Stock { input_config: 0,drop_mode: 0,candidate: 1 },external_desktop_drop: 0 };
        let receiver = [receiver];
        let invalid = InputBatch { structurals: span(&rows),windows: span(&receiver),..invalid };
        assert_eq!(unsafe { with_batch(&invalid, |_| Ok(())) },Err(Refusal::Overflow));
    }
    #[test]
    fn structural_claim_rejects_fabricated_receiver_keys() {
        let mut v = CClaim { key: 1,generation: 2,kind: 2,lifetime: 3,root_id: 0,
            source: End { token: 0,incarnation: 0 },destination: End { token: 4,incarnation: 5 },
            roots: span(&[]),window_id: 6,source_layer: 7,channel: 0,client: 0,root_claim: 8 };
        assert!(matches!(unsafe { claim(&v) }.unwrap().kind,ClaimKind::Structural(_)));
        v.channel=9;
        assert_eq!(unsafe { claim(&v) },Err(Refusal::Invalid));
        v.channel=0; v.client=10;
        assert_eq!(unsafe { claim(&v) },Err(Refusal::Invalid));
    }
    fn registry_rows(roots: &[u32]) -> [CClaim;3] {
        let root=CClaim {key:1,generation:42,kind:0,lifetime:10,root_id:14,
            source:End{token:100,incarnation:100},destination:End{token:200,incarnation:200},
            roots:span(roots),window_id:0,source_layer:0,channel:0,client:0,root_claim:0};
        let receiver=CClaim {key:2,generation:42,kind:1,lifetime:11,root_id:0,
            source:End{token:0,incarnation:0},destination:End{token:200,incarnation:200},
            roots:span(&[]),window_id:-700,source_layer:111,channel:21,client:22,root_claim:1};
        let structural=CClaim {key:3,generation:42,kind:2,lifetime:12,root_id:0,
            source:End{token:0,incarnation:0},destination:End{token:200,incarnation:200},
            roots:span(&[]),window_id:-701,source_layer:11,channel:0,client:0,root_claim:1};
        [root,receiver,structural]
    }
    #[test]
    fn standalone_registry_uses_same_core_with_owned_nested_roots() {
        let roots=[14];let rows=registry_rows(&roots);
        assert_eq!(unsafe { external_desktop_stage_validate_claim_registry(1,span(&rows)) },1);
        let other=[999];let mut changed=rows;changed[0].roots=span(&other);
        assert_eq!(unsafe { external_desktop_stage_validate_claim_registry(1,span(&changed)) },0);
        assert_eq!(unsafe { external_desktop_stage_validate_claim_registry(1,span(&rows)) },1);
    }
    #[test]
    fn standalone_registry_never_makes_alias_or_missing_root_valid() {
        let roots=[14];let rows=registry_rows(&roots);
        let mut bad=rows;bad[2].lifetime=bad[1].lifetime;
        assert_eq!(unsafe { external_desktop_stage_validate_claim_registry(1,span(&bad)) },0);
        let mut bad=rows;bad[1].root_claim=999;
        assert_eq!(unsafe { external_desktop_stage_validate_claim_registry(1,span(&bad)) },0);
        let mut bad=rows;bad[2].channel=1;
        assert_eq!(unsafe { external_desktop_stage_validate_claim_registry(1,span(&bad)) },0);
        let mut bad=rows;bad[2].key=bad[1].key;
        assert_eq!(unsafe { external_desktop_stage_validate_claim_registry(1,span(&bad)) },0);
    }
    #[test]
    fn standalone_registry_span_and_revision_fail_closed_without_live() {
        let invalid=Span {data:std::ptr::null(),len:MAX_CLAIMS+1};
        assert_eq!(unsafe { external_desktop_stage_validate_claim_registry(1,invalid) },0);
        assert_eq!(unsafe { external_desktop_stage_validate_claim_registry(0,span(&[])) },0);
        // Empty structurally valid registry is NOT native factory admission:
        // the real factory independently requires complete owned roots/facts.
        assert_eq!(unsafe { external_desktop_stage_validate_claim_registry(1,span(&[])) },1);
    }
}
// Structural inputs remain a private same-build extension; no new C issuer.
use std::{mem, slice};
use external_desktop_broker_core::authority::Caller;
use external_desktop_broker_core::layout::Rect;
use external_desktop_broker_core::native_authority::{Environment, Lease};
use external_desktop_broker_core::native_frame;
use external_desktop_broker_core::native_presentations::{Presentation, ViewportOrigin, MAX_PRESENTATIONS};
use external_desktop_broker_core::native_stage::*;
use external_desktop_broker_core::native_wire::{
    decode_frame, decode_snapshot, MAX_CURRENT_LONGS, MAX_DESIRED_LONGS,
};

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Span<T> {
    data: *const T,
    len: usize,
}
impl<T> Span<T> {
    /// Caller guarantees initialized readable storage, not just a numeric address.
    unsafe fn read(&self, max: usize) -> Result<&[T], Refusal> {
        if self.len > max
            || self
                .len
                .checked_mul(mem::size_of::<T>())
                .is_none_or(|n| n > isize::MAX as usize)
        {
            return Err(Refusal::Overflow);
        }
        if self.len == 0 {
            return Ok(&[]);
        }
        if self.data.is_null() || !self.data.is_aligned() {
            return Err(Refusal::Invalid);
        }
        // SAFETY: The caller lends one initialized immutable allocation for the call; the byte bound, alignment and nonempty pointer were checked above.
        Ok(unsafe { slice::from_raw_parts(self.data, self.len) })
    }
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct CRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}
impl CRect {
    fn value(self) -> Rect {
        Rect {
            left: self.left,
            top: self.top,
            right: self.right,
            bottom: self.bottom,
        }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Key {
    generation: i64,
    atlas: i64,
    geometry: i64,
    epoch: i64,
}
impl Key {
    fn value(self) -> StageKey {
        StageKey {
            authority_generation: self.generation,
            atlas_revision: self.atlas,
            geometry_revision: self.geometry,
            epoch: self.epoch,
        }
    }
}
impl From<StageKey> for Key {
    fn from(v: StageKey) -> Self {
        Self {
            generation: v.authority_generation,
            atlas: v.atlas_revision,
            geometry: v.geometry_revision,
            epoch: v.epoch,
        }
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
struct End {
    token: i64,
    incarnation: u64,
}
impl End {
    fn value(self) -> Endpoint {
        Endpoint {
            display_token: self.token,
            incarnation: self.incarnation,
        }
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Origin {
    token: i64,
    x: i32,
    y: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct CSeam {
    source: End,
    destination: End,
    edge: u32,
    start: i32,
    end: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Stock {
    input_config: u32,
    drop_mode: u32,
    candidate: u8,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct CReplica {
    key: u64,
    task: i64,
    owner_display: i64,
    destination_display: i64,
    source_rect: CRect,
    destination_rect: CRect,
    input: u8,
    z: i32,
    source: End,
    destination: End,
    roots: Span<u32>,
    root_claim: u64,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct CBinding {
    child: u64,
    presentation: u64,
    transform: [f32; 6],
    crop: CRect,
    region: Span<CRect>,
    stock: Stock,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct CStructuralBinding {
    claim: u64,
    presentation: u64,
    transform: [f32; 6],
    crop: CRect,
    region: Span<CRect>,
    stock: Stock,
    snapshot_can_receive_input: u8,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct CChild {
    task: i64,
    child: u64,
    layer: u32,
    channel: u64,
    client: u64,
    participation: u32,
}

fn child(value: &CChild) -> Result<Child, Refusal> {
    let participation = match value.participation {
        0 => ChildParticipation::Receiver,
        1 => ChildParticipation::NoExportedRow,
        _ => return Err(Refusal::Invalid),
    };
    Ok(Child {
        task_token: value.task,
        child_key: value.child,
        source_layer_id: value.layer,
        channel_key: value.channel,
        client_window_key: value.client,
        participation,
    })
}
#[repr(C)]
#[derive(Clone, Copy)]
struct COutput {
    token: i64,
    incarnation: u64,
    rotation: u8,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct CClaim {
    key: u64,
    generation: i64,
    kind: u32,
    lifetime: u64,
    root_id: u32,
    source: End,
    destination: End,
    roots: Span<u32>,
    window_id: i32,
    source_layer: u32,
    channel: u64,
    client: u64,
    root_claim: u64,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct CRelease {
    claim: CClaim,
    object_retired: u8,
    removal_fence: u64,
    reported_sequence: i64,
    submissions_fenced: u8,
    all_epoch_tails_drained: u8,
}
#[repr(C)]
pub struct InputRetirement {
    reported_sequence: i64,
    publication_serial: u64,
    main_thread_pass: u64,
    complete: u8,
    present_claim_keys: Span<u64>,
    registry_revision: u64,
    claims: Span<CClaim>,
    releases: Span<CRelease>,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Identity {
    id: i32,
    lifetime: u64,
    channel: u64,
    client: u64,
    destination: End,
    has_tag: u8,
    tag: Key,
    presentation: u64,
    has_lineage: u8,
    source_layer: u32,
    roots: Span<u32>,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct CWindow {
    identity: Identity,
    transform: [f32; 6],
    crop: CRect,
    region: Span<CRect>,
    stock: Stock,
    external_desktop_drop: u8,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct CStructuralIdentity {
    id: i32,
    lifetime: u64,
    destination: End,
    has_tag: u8,
    tag: Key,
    presentation: u64,
    has_lineage: u8,
    source_layer: u32,
    roots: Span<u32>,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct CStructural {
    identity: CStructuralIdentity,
    transform: [f32; 6],
    crop: CRect,
    region: Span<CRect>,
    stock: Stock,
    snapshot_can_receive_input: u8,
    has_input_token: u8,
    has_client_token: u8,
    external_desktop_drop: u8,
}
#[repr(C)]
pub struct InputStage {
    key: Key,
    lease_generation: i64,
    lease_uid: i32,
    lease_user: i32,
    expires_at: i64,
    current: Span<i64>,
    desired: Span<i64>,
    origins: Span<Origin>,
    replicas: Span<CReplica>,
    bindings: Span<CBinding>,
    seams: Span<CSeam>,
    structural_bindings: Span<CStructuralBinding>,
}
#[repr(C)]
pub struct InputLive {
    uid: i32,
    user: i32,
    package_name: Span<u8>,
    signer: [u8; 32],
    shared_uid: u8,
    active_user: i32,
    enabled: u8,
    locked: u8,
    now: i64,
    environment_snapshot: Span<i64>,
    current: Span<i64>,
    outputs: Span<COutput>,
    children: Span<CChild>,
    prepared: u8,
    prepared_key: Key,
    prepared_desired: Span<i64>,
    prepared_origins: Span<Origin>,
    prepared_seams: Span<CSeam>,
    applied: u8,
    applied_key: Key,
    reported_sequence: i64,
    applied_origins: Span<Origin>,
    applied_seams: Span<CSeam>,
    removal_committed_and_reported: u8,
    registry_revision: u64,
    claims: Span<CClaim>,
    releases: Span<CRelease>,
}
#[repr(C)]
pub struct InputBatch {
    sequence: i64,
    observed_at: i64,
    complete: u8,
    windows: Span<CWindow>,
    structurals: Span<CStructural>,
}
/// Truthful pre-apply subset. Deliberately no children, claims, prepared key,
/// native input epoch or fabricated SF observation.
#[repr(C)]
pub struct InputIntent {
    uid: i32, user: i32, package_name: Span<u8>, signer: [u8; 32], shared_uid: u8,
    active_user: i32, enabled: u8, locked: u8, now: i64,
    atlas_revision: i64, lease_generation: i64, lease_uid: i32, lease_user: i32, expires_at: i64,
    environment_snapshot: Span<i64>, current: Span<i64>, desired: Span<i64>,
    outputs: Span<COutput>, origins: Span<Origin>, seams: Span<CSeam>,
    observed_outputs: Span<COutput>,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct CPresentation {
    task: i64, owner_display: i64, destination_display: i64,
    source_rect: CRect, destination_rect: CRect, input: u8, z: i32,
}
#[repr(C)]
#[derive(Default)]
pub struct ResultValue {
    phase: u32,
    transition: u32,
    refusal: u32,
    route: u32,
    has_active: u8,
    has_pending: u8,
    revoked: u8,
    active: Key,
    pending: Key,
    transition_key: Key,
    // Zero means none. Issued by this Context only; not an APK revision/token.
    intent_handle: u64,
}
#[repr(C)]
pub struct Context {
    owner: Owner,
}
#[repr(C)]
pub struct AuthorityWitness {
    _private: [u8; 0],
}

/// Exact private Rust envelope, owned by the trusted lender's stack for the
/// whole synchronous C++ call. Only its address crosses C; the opaque ZST tag
/// above is NEVER dereferenced. The foreign caller must not invent, retain or
/// asynchronously use this pointer. No claim about arbitrary C memory follows.
struct AuthorityBorrow<'a> {
    view: &'a dyn AuthorityView,
}

/// Lend the exact stack envelope to trusted synchronous native code. The
/// callback must not retain or asynchronously use its raw pointer; all foreign
/// calls still require the private header's unsafe memory/serialization contract.
/// No envelope layout, issuer or arbitrary-memory validity is exposed to C.
pub fn with_authority_view<R>(
    view: &dyn AuthorityView,
    call: impl FnOnce(*const AuthorityWitness) -> R,
) -> R {
    let envelope = AuthorityBorrow { view };
    call((&envelope as *const AuthorityBorrow<'_>).cast())
}

fn boolean(v: u8) -> Result<bool, Refusal> {
    match v {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(Refusal::Invalid),
    }
}
fn stock(v: Stock) -> Result<StockState, Refusal> {
    Ok(StockState {
        input_config: v.input_config,
        drop_mode: v.drop_mode,
        receiver_candidate: boolean(v.candidate)?,
    })
}
unsafe fn origins(v: &Span<Origin>) -> Result<Vec<ViewportOrigin>, Refusal> {
    // SAFETY: The native caller keeps the input span initialized and immutable until return; read checks the size and alignment.
    Ok(unsafe { v.read(native_frame::MAX_DISPLAYS) }?
        .iter()
        .map(|r| ViewportOrigin {
            display_token: r.token,
            x: r.x,
            y: r.y,
        })
        .collect())
}
unsafe fn seams(v: &Span<CSeam>) -> Result<Vec<Seam>, Refusal> {
    // SAFETY: The native caller keeps the input span initialized and immutable until return; read checks the size and alignment.
    unsafe { v.read(MAX_PRESENTATIONS) }?
        .iter()
        .map(|r| {
            Ok(Seam {
                source: r.source.value(),
                destination: r.destination.value(),
                edge: match r.edge {
                    0 => Edge::Left,
                    1 => Edge::Right,
                    2 => Edge::Top,
                    3 => Edge::Bottom,
                    _ => return Err(Refusal::Invalid),
                },
                start: r.start,
                end: r.end,
            })
        })
        .collect()
}
unsafe fn rects(v: &Span<CRect>) -> Result<Vec<Rect>, Refusal> {
    // SAFETY: The native caller keeps the input span initialized and immutable until return; read checks the size and alignment.
    Ok(unsafe { v.read(MAX_RECTS_PER_WINDOW) }?
        .iter()
        .map(|r| r.value())
        .collect())
}
unsafe fn claim(v: &CClaim) -> Result<Claim<'_>, Refusal> {
    Ok(Claim {
        key: v.key,
        authority_generation: v.generation,
        kind: match v.kind {
            0 => ClaimKind::Root(RootClaim {
                lifetime_key: v.lifetime,
                owned_root_id: v.root_id,
                source: v.source.value(),
                destination: v.destination.value(),
                // SAFETY: The native caller keeps the roots span initialized and immutable until return; read checks the size and alignment.
                mirror_roots: unsafe { v.roots.read(MAX_MIRROR_ROOTS) }?,
            }),
            1 => ClaimKind::Window(WindowClaim {
                lifetime_key: v.lifetime,
                window_id: v.window_id,
                source_layer_id: v.source_layer,
                channel_key: v.channel,
                client_window_key: v.client,
                destination: v.destination.value(),
                root_claim_key: v.root_claim,
            }),
            2 => {
                if v.channel != 0 || v.client != 0 { return Err(Refusal::Invalid); }
                ClaimKind::Structural(StructuralClaim {
                    lifetime_key: v.lifetime, window_id: v.window_id,
                    source_layer_id: v.source_layer, destination: v.destination.value(),
                    root_claim_key: v.root_claim,
                })
            }
            _ => return Err(Refusal::Invalid),
        },
    })
}
unsafe fn identity(v: &Identity) -> Result<WindowIdentity<'_>, Refusal> {
    Ok(WindowIdentity {
        window_id: v.id,
        window_lifetime_key: v.lifetime,
        channel_key: v.channel,
        client_window_key: v.client,
        destination: v.destination.value(),
        tag: if boolean(v.has_tag)? {
            Some(Tag {
                stage: v.tag.value(),
                presentation_key: v.presentation,
            })
        } else {
            None
        },
        lineage: if boolean(v.has_lineage)? {
            Some(Lineage {
                source_layer_id: v.source_layer,
                // SAFETY: The native caller keeps the roots span initialized and immutable until return; read checks the size and alignment.
                mirror_roots: unsafe { v.roots.read(MAX_MIRROR_ROOTS) }?,
            })
        } else {
            None
        },
    })
}

/// PRIVATE same-build export, never an issuer/authority/activation result.
/// # Safety
/// The input span and nested root spans obey the header's initialized-readable
/// memory contract for this synchronous call. No pointer is retained.
#[no_mangle]
pub unsafe extern "C" fn external_desktop_stage_validate_claim_registry(revision: u64, input: Span<CClaim>) -> u8 {
    let result = (|| -> Result<(), Refusal> {
        // SAFETY: The native caller keeps the input span initialized and immutable until return; read checks the size and alignment.
        let input = unsafe { input.read(MAX_CLAIMS) }?;
        let mut rows = Vec::new();
        rows.try_reserve_exact(input.len()).map_err(|_| Refusal::Overflow)?;
        // SAFETY: The containing input owns the nested root spans for this call; decoding borrows them no longer than that input.
        for row in input { rows.push(unsafe { claim(row) }?); }
        super::owned::validate_claim_registry(revision, &rows)
    })();
    u8::from(result.is_ok())
}

unsafe fn release(v: &CRelease) -> Result<ReleaseProof<'_>, Refusal> {
    // SAFETY: The containing input owns the nested root spans for this call; decoding borrows them no longer than that input.
    Ok(ReleaseProof { claim: unsafe { claim(&v.claim) }?,
        object_retired: boolean(v.object_retired)?, committed_removal_fence: v.removal_fence,
        reported_sequence: v.reported_sequence,
        all_referencing_submissions_fenced: boolean(v.submissions_fenced)?,
        all_epoch_streams_queues_tails_drained: boolean(v.all_epoch_tails_drained)? })
}

/// # Safety
/// All nonnull context/input/output pointers and spans must be initialized,
/// aligned, readable TCB-owned memory, exclusively serialized for this call.
/// The native owner, not an APK, establishes actual publication completeness,
/// object/group destruction and all-epoch transport/removal completion. This
/// entry deliberately requires no fresh authority or fabricated Live.
#[no_mangle]
pub unsafe extern "C" fn external_desktop_stage_retire_claims(c: *mut Context, input: *const InputRetirement,
        output: *mut ResultValue) -> u8 {
    if c.is_null() || input.is_null() || output.is_null()
        || !c.is_aligned()
        || !input.is_aligned()
        || !output.is_aligned() { return 0; }
    let parsed = (|| -> Result<Outcome, Refusal> {
        // SAFETY: The caller keeps the aligned, initialized input record immutable throughout the call; the pointer was checked above.
        let v = unsafe { &*input };
        let complete = boolean(v.complete)?;
        // SAFETY: The native caller keeps the present claim keys span initialized and immutable until return; read checks the size and alignment.
        let present = unsafe { v.present_claim_keys.read(MAX_CLAIMS) }?;
        // SAFETY: The native caller keeps the claims span initialized and immutable until return; read checks the size and alignment.
        let raw = unsafe { v.claims.read(MAX_CLAIMS) }?;
        // SAFETY: The native caller keeps the releases span initialized and immutable until return; read checks the size and alignment.
        let raw_releases = unsafe { v.releases.read(MAX_CLAIMS) }?;
        let mut rows = Vec::new();
        rows.try_reserve_exact(raw.len()).map_err(|_| Refusal::Overflow)?;
        // SAFETY: The containing input owns the nested root spans for this call; decoding borrows them no longer than that input.
        for r in raw { rows.push(unsafe { claim(r) }?); }
        let mut releases = Vec::new();
        releases.try_reserve_exact(raw_releases.len()).map_err(|_| Refusal::Overflow)?;
        // SAFETY: The containing input owns the nested root spans for this call; decoding borrows them no longer than that input.
        for r in raw_releases { releases.push(unsafe { release(r) }?); }
        let registry = ClaimRegistry { revision: v.registry_revision, rows: &rows, releases: &releases };
        let observation = RetirementObservation { reported_sequence: v.reported_sequence,
            publication_serial: v.publication_serial, main_thread_pass: v.main_thread_pass,
            complete, present_claim_keys: present };
        // SAFETY: The caller serializes access to the live context returned by create; no reference to its owner escapes.
        unsafe { (*c).owner.retire(&registry, &observation) }
    })();
    match parsed {
        // SAFETY: The caller supplies exclusive, aligned, writable output storage for this synchronous result.
        Ok(value) => { unsafe { output.write(result(value)) }; 1 },
        Err(_) => 0,
    }
}
unsafe fn structural_identity(v: &CStructuralIdentity) -> Result<StructuralIdentity<'_>, Refusal> {
    Ok(StructuralIdentity {
        window_id: v.id, lifetime_key: v.lifetime, destination: v.destination.value(),
        tag: if boolean(v.has_tag)? { Some(Tag { stage: v.tag.value(),
            presentation_key: v.presentation }) } else { None },
        lineage: if boolean(v.has_lineage)? { Some(Lineage { source_layer_id: v.source_layer,
            // SAFETY: The native caller keeps the roots span initialized and immutable until return; read checks the size and alignment.
            mirror_roots: unsafe { v.roots.read(MAX_MIRROR_ROOTS) }? }) } else { None },
    })
}
unsafe fn with_stage<R>(
    v: &InputStage,
    f: impl FnOnce(&Stage<'_>) -> Result<R, Refusal>,
) -> Result<R, Refusal> {
    let current =
        // SAFETY: The native caller keeps the current span initialized and immutable until return; read checks the size and alignment.
        decode_snapshot(unsafe { v.current.read(MAX_CURRENT_LONGS) }?).ok_or(Refusal::Invalid)?;
    let desired =
        // SAFETY: The native caller keeps the desired span initialized and immutable until return; read checks the size and alignment.
        decode_frame(unsafe { v.desired.read(MAX_DESIRED_LONGS) }?).ok_or(Refusal::Invalid)?;
    let snapshot = current.snapshot();
    let frame = desired.frame();
    // SAFETY: The containing record lends these initialized nested spans through this call; the decoder bounds each slice before copying.
    let os = unsafe { origins(&v.origins) }?;
    // SAFETY: The containing record lends these initialized nested spans through this call; the decoder bounds each slice before copying.
    let ss = unsafe { seams(&v.seams) }?;
    // SAFETY: The native caller keeps the replicas span initialized and immutable until return; read checks the size and alignment.
    let replicas: Vec<_> = unsafe { v.replicas.read(MAX_PRESENTATIONS) }?
        .iter()
        .map(|r| {
            Ok(Replica {
                presentation_key: r.key,
                geometry: Presentation {
                    task_token: r.task,
                    owning_display_token: r.owner_display,
                    destination_display_token: r.destination_display,
                    source: r.source_rect.value(),
                    destination: r.destination_rect.value(),
                    input_enabled: boolean(r.input)?,
                    z_order: r.z,
                },
                source: r.source.value(),
                destination: r.destination.value(),
                // SAFETY: The native caller keeps the roots span initialized and immutable until return; read checks the size and alignment.
                mirror_roots: unsafe { r.roots.read(MAX_MIRROR_ROOTS) }?,
                root_claim_key: r.root_claim,
            })
        })
        .collect::<Result<_, Refusal>>()?;
    // SAFETY: The native caller keeps the bindings span initialized and immutable until return; read checks the size and alignment.
    let rows = unsafe { v.bindings.read(MAX_BINDINGS) }?;
    // SAFETY: The native caller keeps the structural bindings span initialized and immutable until return; read checks the size and alignment.
    let sr = unsafe { v.structural_bindings.read(MAX_BINDINGS) }?;
    if rows.len().checked_add(sr.len()).is_none_or(|n| n > MAX_BINDINGS)
        || rows.iter().map(|r| r.region.len).chain(sr.iter().map(|r| r.region.len))
            .try_fold(0usize, |n, k| n.checked_add(k)).is_none_or(|n| n > MAX_RECTS) {
        return Err(Refusal::Overflow);
    }
    if rows
        .iter()
        .try_fold(0usize, |n, r| n.checked_add(r.region.len))
        .is_none_or(|n| n > MAX_RECTS)
    {
        return Err(Refusal::Overflow);
    }
    let regions = rows
        .iter()
        // SAFETY: The containing record lends these initialized nested spans through this call; the decoder bounds each slice before copying.
        .map(|r| unsafe { rects(&r.region) })
        .collect::<Result<Vec<_>, _>>()?;
    let bindings = rows
        .iter()
        .zip(&regions)
        .map(|(r, region)| {
            Ok(Binding {
                child_key: r.child,
                presentation_key: r.presentation,
                transform: Transform(r.transform),
                crop: r.crop.value(),
                region,
                stock: stock(r.stock)?,
            })
        })
        .collect::<Result<Vec<_>, Refusal>>()?;
    // SAFETY: The containing record lends these initialized nested spans through this call; the decoder bounds each slice before copying.
    let structural_regions = sr.iter().map(|r| unsafe { rects(&r.region) })
        .collect::<Result<Vec<_>, _>>()?;
    let structural_bindings = sr.iter().zip(&structural_regions).map(|(r, region)| {
        Ok(StructuralBinding {
            claim_key: r.claim, presentation_key: r.presentation, transform: Transform(r.transform),
            crop: r.crop.value(), region, stock: stock(r.stock)?,
            snapshot_can_receive_input: boolean(r.snapshot_can_receive_input)?,
        })
    }).collect::<Result<Vec<_>, Refusal>>()?;
    f(&Stage {
        key: v.key.value(),
        lease: Lease {
            generation: v.lease_generation,
            uid: v.lease_uid,
            user_id: v.lease_user,
        },
        expires_at: v.expires_at,
        current: &snapshot,
        desired: &frame,
        origins: &os,
        replicas: &replicas,
        bindings: &bindings,
        structural_bindings: &structural_bindings,
        seams: &ss,
    })
}
unsafe fn with_live<R>(
    v: &InputLive,
    f: impl FnOnce(&Live<'_>) -> Result<R, Refusal>,
) -> Result<R, Refusal> {
    let current =
        // SAFETY: The native caller keeps the current span initialized and immutable until return; read checks the size and alignment.
        decode_snapshot(unsafe { v.current.read(MAX_CURRENT_LONGS) }?).ok_or(Refusal::Invalid)?;
    // SAFETY: The native caller keeps the environment snapshot span initialized and immutable until return; read checks the size and alignment.
    let env = decode_snapshot(unsafe { v.environment_snapshot.read(MAX_CURRENT_LONGS) }?)
        .ok_or(Refusal::Invalid)?;
    let snapshot = current.snapshot();
    let environment = env.snapshot();
    if !environment.tasks.is_empty() {
        return Err(Refusal::Invalid);
    }
    let package =
        // SAFETY: The native caller keeps the package name span initialized and immutable until return; read checks the size and alignment.
        std::str::from_utf8(unsafe { v.package_name.read(255) }?).map_err(|_| Refusal::Invalid)?;
    // SAFETY: The native caller keeps the outputs span initialized and immutable until return; read checks the size and alignment.
    let outputs = unsafe { v.outputs.read(native_frame::MAX_DISPLAYS) }?
        .iter()
        .map(|r| {
            Ok(Output {
                display: *environment
                    .topology
                    .displays
                    .iter()
                    .find(|d| d.token == r.token)
                    .ok_or(Refusal::Invalid)?,
                incarnation: r.incarnation,
                rotation: r.rotation,
            })
        })
        .collect::<Result<Vec<_>, Refusal>>()?;
    // SAFETY: The native caller keeps the children span initialized and immutable until return; read checks the size and alignment.
    let children: Vec<_> = unsafe { v.children.read(MAX_BINDINGS) }?
        .iter()
        .map(child)
        .collect::<Result<Vec<_>, Refusal>>()?;
    let desired = if boolean(v.prepared)? {
        Some(
            // SAFETY: The native caller keeps the prepared desired span initialized and immutable until return; read checks the size and alignment.
            decode_frame(unsafe { v.prepared_desired.read(MAX_DESIRED_LONGS) }?)
                .ok_or(Refusal::Invalid)?,
        )
    } else {
        None
    };
    let frame = desired.as_ref().map(|d| d.frame());
    // SAFETY: The containing record lends these initialized nested spans through this call; the decoder bounds each slice before copying.
    let po = unsafe { origins(&v.prepared_origins) }?;
    // SAFETY: The containing record lends these initialized nested spans through this call; the decoder bounds each slice before copying.
    let ps = unsafe { seams(&v.prepared_seams) }?;
    // SAFETY: The containing record lends these initialized nested spans through this call; the decoder bounds each slice before copying.
    let ao = unsafe { origins(&v.applied_origins) }?;
    // SAFETY: The containing record lends these initialized nested spans through this call; the decoder bounds each slice before copying.
    let ass = unsafe { seams(&v.applied_seams) }?;
    // SAFETY: The native caller keeps the claims span initialized and immutable until return; read checks the size and alignment.
    let claims = unsafe { v.claims.read(MAX_CLAIMS) }?
        .iter()
        // SAFETY: The containing input owns the nested root spans for this call; decoding borrows them no longer than that input.
        .map(|r| unsafe { claim(r) })
        .collect::<Result<Vec<_>, _>>()?;
    // SAFETY: The native caller keeps the releases span initialized and immutable until return; read checks the size and alignment.
    let releases = unsafe { v.releases.read(MAX_CLAIMS) }?
        .iter()
        // SAFETY: The containing input owns the nested root spans for this call; decoding borrows them no longer than that input.
        .map(|r| unsafe { release(r) })
        .collect::<Result<Vec<_>, Refusal>>()?;
    let registry = ClaimRegistry {
        revision: v.registry_revision,
        rows: &claims,
        releases: &releases,
    };
    f(&Live {
        caller: Caller {
            uid: v.uid,
            user_id: v.user,
            package_name: package,
            signer_sha256: v.signer,
            shared_uid: boolean(v.shared_uid)?,
        },
        environment: Environment {
            active_user_id: v.active_user,
            user_enabled: boolean(v.enabled)?,
            locked: boolean(v.locked)?,
            topology: environment.topology,
        },
        outputs: &outputs,
        children: &children,
        snapshot: &snapshot,
        prepared: frame.as_ref().map(|d| PreparedGeometry {
            key: v.prepared_key.value(),
            desired: d,
            origins: &po,
            seams: &ps,
        }),
        applied: if boolean(v.applied)? {
            Some(AppliedGeometry {
                key: v.applied_key.value(),
                reported_sequence: v.reported_sequence,
                origins: &ao,
                seams: &ass,
                removal_committed_and_reported: boolean(v.removal_committed_and_reported)?,
            })
        } else {
            None
        },
        claims: &registry,
        now: v.now,
    })
}

unsafe fn with_intent<R>(v: &InputIntent,
        f: impl FnOnce(&Intent<'_>, &IntentObservation<'_>) -> Result<R, Refusal>) -> Result<R, Refusal> {
    // SAFETY: The native caller keeps the current span initialized and immutable until return; read checks the size and alignment.
    let current = decode_snapshot(unsafe { v.current.read(MAX_CURRENT_LONGS) }?).ok_or(Refusal::Invalid)?;
    // SAFETY: The native caller keeps the desired span initialized and immutable until return; read checks the size and alignment.
    let desired = decode_frame(unsafe { v.desired.read(MAX_DESIRED_LONGS) }?).ok_or(Refusal::Invalid)?;
    // SAFETY: The native caller keeps the environment snapshot span initialized and immutable until return; read checks the size and alignment.
    let env = decode_snapshot(unsafe { v.environment_snapshot.read(MAX_CURRENT_LONGS) }?).ok_or(Refusal::Invalid)?;
    let snapshot = current.snapshot(); let frame = desired.frame(); let environment = env.snapshot();
    if !environment.tasks.is_empty() { return Err(Refusal::Invalid); }
    let caller = Caller { uid: v.uid, user_id: v.user,
        // SAFETY: The native caller keeps the package name span initialized and immutable until return; read checks the size and alignment.
        package_name: std::str::from_utf8(unsafe { v.package_name.read(255) }?).map_err(|_| Refusal::Invalid)?,
        signer_sha256: v.signer, shared_uid: boolean(v.shared_uid)? };
    // SAFETY: The native caller keeps the outputs span initialized and immutable until return; read checks the size and alignment.
    let outputs = unsafe { v.outputs.read(native_frame::MAX_DISPLAYS) }?.iter().map(|r|
        Ok(Output { display: *environment.topology.displays.iter().find(|d| d.token == r.token)
            .ok_or(Refusal::Invalid)?, incarnation: r.incarnation, rotation: r.rotation }))
        .collect::<Result<Vec<_>, Refusal>>()?;
    // SAFETY: The native caller keeps the observed outputs span initialized and immutable until return; read checks the size and alignment.
    let observed_outputs = unsafe { v.observed_outputs.read(native_frame::MAX_DISPLAYS) }?.iter().map(|r|
        Ok(Output { display: *environment.topology.displays.iter().find(|d| d.token == r.token)
            .ok_or(Refusal::Invalid)?, incarnation: r.incarnation, rotation: r.rotation }))
        .collect::<Result<Vec<_>, Refusal>>()?;
    // SAFETY: The containing record lends these initialized nested spans through this call; the decoder bounds each slice before copying.
    let origins = unsafe { origins(&v.origins) }?;
    // SAFETY: The containing record lends these initialized nested spans through this call; the decoder bounds each slice before copying.
    let seams = unsafe { seams(&v.seams) }?;
    f(&Intent { atlas_revision: v.atlas_revision,
        lease: Lease { generation: v.lease_generation, uid: v.lease_uid, user_id: v.lease_user },
        expires_at: v.expires_at, caller, current: &snapshot, desired: &frame,
        origins: &origins, seams: &seams, outputs: &outputs },
        &IntentObservation { caller, environment: Environment { active_user_id: v.active_user,
            user_enabled: boolean(v.enabled)?, locked: boolean(v.locked)?, topology: environment.topology },
            outputs: &observed_outputs, now: v.now })
}
unsafe fn with_batch<R>(
    v: &InputBatch,
    f: impl FnOnce(&Batch<'_>) -> Result<R, Refusal>,
) -> Result<R, Refusal> {
    // SAFETY: The native caller keeps the windows span initialized and immutable until return; read checks the size and alignment.
    let rows = unsafe { v.windows.read(MAX_BINDINGS) }?;
    // SAFETY: The native caller keeps the structurals span initialized and immutable until return; read checks the size and alignment.
    let sr = unsafe { v.structurals.read(MAX_BINDINGS) }?;
    if rows.len().checked_add(sr.len()).is_none_or(|n| n > MAX_BINDINGS)
        || rows.iter().map(|r| r.region.len).chain(sr.iter().map(|r| r.region.len))
            .try_fold(0usize, |n, k| n.checked_add(k)).is_none_or(|n| n > MAX_RECTS) {
        return Err(Refusal::Overflow);
    }
    if rows
        .iter()
        .try_fold(0usize, |n, r| n.checked_add(r.region.len))
        .is_none_or(|n| n > MAX_RECTS)
    {
        return Err(Refusal::Overflow);
    }
    let regions = rows
        .iter()
        // SAFETY: The containing record lends these initialized nested spans through this call; the decoder bounds each slice before copying.
        .map(|r| unsafe { rects(&r.region) })
        .collect::<Result<Vec<_>, _>>()?;
    let windows = rows
        .iter()
        .zip(&regions)
        .map(|(r, region)| {
            Ok(Window {
                // SAFETY: The containing input owns the nested root spans for this call; decoding borrows them no longer than that input.
                identity: unsafe { identity(&r.identity) }?,
                transform: Transform(r.transform),
                crop: r.crop.value(),
                region,
                stock: stock(r.stock)?,
                external_desktop_drop_all: boolean(r.external_desktop_drop)?,
            })
        })
        .collect::<Result<Vec<_>, Refusal>>()?;
    // SAFETY: The containing record lends these initialized nested spans through this call; the decoder bounds each slice before copying.
    let structural_regions = sr.iter().map(|r| unsafe { rects(&r.region) })
        .collect::<Result<Vec<_>, _>>()?;
    let structurals = sr.iter().zip(&structural_regions).map(|(r, region)| {
        Ok(StructuralRow {
            // SAFETY: The containing input owns the nested root spans for this call; decoding borrows them no longer than that input.
            identity: unsafe { structural_identity(&r.identity) }?,
            transform: Transform(r.transform), crop: r.crop.value(), region, stock: stock(r.stock)?,
            snapshot_can_receive_input: boolean(r.snapshot_can_receive_input)?,
            has_input_token: boolean(r.has_input_token)?, has_client_token: boolean(r.has_client_token)?,
            external_desktop_drop_all: boolean(r.external_desktop_drop)?,
        })
    }).collect::<Result<Vec<_>, Refusal>>()?;
    f(&Batch {
        sequence: v.sequence,
        observed_at: v.observed_at,
        complete: boolean(v.complete)?,
        windows: &windows,
        structurals: &structurals,
    })
}
fn result(v: Outcome) -> ResultValue {
    let mut out = ResultValue {
        phase: match v.phase {
            Phase::Empty => 0,
            Phase::PendingDropAll => 1,
            Phase::PendingEnabled => 2,
            Phase::Active => 3,
            Phase::ActiveBlocked => 4,
            Phase::Revoked => 5,
        },
        has_active: u8::from(v.active.is_some()),
        has_pending: u8::from(v.pending.is_some()),
        active: v.active.map_or(Key::default(), Key::from),
        pending: v.pending.map_or(Key::default(), Key::from),
        revoked: u8::from(v.revoked),
        intent_handle: v.intent.unwrap_or(0),
        ..ResultValue::default()
    };
    if let Some(t) = v.transition {
        let (kind, k) = match t {
            Transition::EnableOwnedDrop(k) => (1, k),
            Transition::Activated(k) => (2, k),
            Transition::Refreshed(k) => (3, k),
        };
        out.transition = kind;
        out.transition_key = k.into();
    }
    out.route = match v.route {
        None => 0,
        Some(Route::OrdinaryUnclaimed) => 1,
        Some(Route::AdmittedBlocked) => 2,
        Some(Route::AdmittedValid) => 3,
    };
    out.refusal = match v.refusal {
        None => 0,
        Some(r) => match r {
            Refusal::Invalid => 1,
            Refusal::Overflow => 2,
            Refusal::Stale => 3,
            Refusal::Revoked => 4,
            Refusal::Incomplete => 5,
            Refusal::Ambiguous => 6,
            Refusal::Foreign => 7,
            Refusal::NotDropped => 8,
            Refusal::NotEnabled => 9,
            Refusal::Recreated => 10,
            Refusal::GeometryChanged => 11,
            Refusal::ClaimsChanged => 12,
        },
    };
    out
}
unsafe fn invoke(
    ctx: *mut Context,
    authority: *const AuthorityWitness,
    live: *const InputLive,
    out: *mut ResultValue,
    action: impl FnOnce(&mut Owner, &dyn AuthorityView, &Live<'_>) -> Result<Outcome, Refusal>,
) -> u8 {
    if ctx.is_null() || authority.is_null() || live.is_null() || out.is_null() {
        return 0;
    }
    // SAFETY: the private header requires the EXACT live AuthorityBorrow
    // envelope, not an Authority or an opaque ZST allocation. No reference
    // escapes action; Owner stores only owned values + lifetime-free keys.
    let value = unsafe {
        with_live(&*live, |l| {
            let borrowed = &*authority.cast::<AuthorityBorrow<'_>>();
            action(&mut (*ctx).owner, borrowed.view, l)
        })
    };
    match value {
        Ok(v) => {
            // SAFETY: The caller supplies exclusive, aligned, writable output storage for this synchronous result.
            unsafe { out.write(result(v)) };
            1
        }
        Err(_) => 0,
    }
}
#[no_mangle]
pub extern "C" fn external_desktop_stage_create() -> *mut Context {
    Box::into_raw(Box::new(Context {
        owner: Owner::new(),
    }))
}
/// # Safety
/// A non-null pointer must name the exact live Context, exclusively owned,
/// with no call in flight, as required by the private header. Do not reuse it.
#[no_mangle]
pub unsafe extern "C" fn external_desktop_stage_destroy(ctx: *mut Context) {
    if !ctx.is_null() {
        // SAFETY: Destroy takes sole ownership of the exact pointer returned by create, once, after all outstanding borrows end.
        drop(unsafe { Box::from_raw(ctx) });
    }
}
/// # Safety
/// Same synchronous initialized-span/exclusive Context/lender rules as submit.
/// Admission copies original broker values; it does NOT apply Tasks or ACK.
#[no_mangle]
pub unsafe extern "C" fn external_desktop_stage_admit_intent(c: *mut Context, a: *const AuthorityWitness,
        i: *const InputIntent, o: *mut ResultValue) -> u8 {
    if c.is_null() || a.is_null() || i.is_null() || o.is_null() { return 0; }
    // SAFETY: The lender keeps the exact witness and intent spans live through the callback; the dispatcher lends the context exclusively.
    let value = unsafe { with_intent(&*i, |intent, observation| {
        let borrowed = &*a.cast::<AuthorityBorrow<'_>>();
        (*c).owner.admit(intent, borrowed.view, observation)
    }) };
    // SAFETY: The caller supplies exclusive, aligned, writable output storage for this synchronous result.
    match value { Ok(value) => { unsafe { o.write(result(value)); } 1 }, Err(_) => 0 }
}

/// # Safety
/// Same initialized-span, exclusive Context and synchronous lender rules as
/// admission. Renewal does not renew the broker lease or enable native input.
#[no_mangle]
pub unsafe extern "C" fn external_desktop_stage_renew_intent(c: *mut Context, a: *const AuthorityWitness,
        i: *const InputIntent, handle: u64, o: *mut ResultValue) -> u8 {
    if c.is_null() || a.is_null() || i.is_null() || o.is_null() { return 0; }
    // SAFETY: The lender keeps the exact witness and intent spans live through the callback; the dispatcher lends the context exclusively.
    let value = unsafe { with_intent(&*i, |intent, observation| {
        let borrowed = &*a.cast::<AuthorityBorrow<'_>>();
        (*c).owner.renew(handle, intent, borrowed.view, observation)
    }) };
    // SAFETY: The caller supplies exclusive, aligned, writable output storage for this synchronous result.
    match value { Ok(value) => { unsafe { o.write(result(value)); } 1 }, Err(_) => 0 }
}

/// # Safety
/// Same lender/exclusive Context rules; output names capacity writable initialized
/// CPresentation slots. No borrowed span survives. This is NOT native readiness.
#[no_mangle]
pub unsafe extern "C" fn external_desktop_stage_intent_plan(c: *mut Context, a: *const AuthorityWitness,
        observation: *const InputIntent, handle: u64, output: *mut CPresentation,
        capacity: usize, length: *mut usize, out: *mut ResultValue) -> u8 {
    if c.is_null() || a.is_null() || observation.is_null() || length.is_null() || out.is_null()
        || capacity > MAX_PRESENTATIONS || (capacity != 0 && output.is_null()) { return 0; }
    // SAFETY: The caller supplies exclusive, aligned, writable output storage for this synchronous result.
    unsafe { length.write(0); }
    // SAFETY: The lender keeps the exact witness and intent spans live through the callback; the dispatcher lends the context exclusively.
    let value = unsafe { with_intent(&*observation, |_, observed| {
        let borrowed = &*a.cast::<AuthorityBorrow<'_>>();
        (*c).owner.intent_plan(handle, borrowed.view, observed)
    }) };
    let Ok(mut value) = value else { return 0; };
    if value.refusal.is_none() && value.presentations.len() > capacity {
        value.refusal = Some(Refusal::Overflow);
    }
    if value.refusal.is_none() {
        for (index, row) in value.presentations.iter().enumerate() {
            let rect = |r: Rect| CRect { left: r.left, top: r.top, right: r.right, bottom: r.bottom };
            // SAFETY: The caller supplies capacity writable presentation slots and the row count was checked against capacity before the loop.
            unsafe { output.add(index).write(CPresentation {
                task: row.task_token, owner_display: row.owning_display_token,
                destination_display: row.destination_display_token,
                source_rect: rect(row.source), destination_rect: rect(row.destination),
                input: u8::from(row.input_enabled), z: row.z_order,
            }); }
        }
        // SAFETY: The caller supplies exclusive, aligned, writable output storage for this synchronous result.
        unsafe { length.write(value.presentations.len()); }
    }
    // SAFETY: The caller supplies exclusive, aligned, writable output storage for this synchronous result.
    unsafe { out.write(result(value)); }
    1
}

/// # Safety
/// Same synchronous initialized-span/exclusive Context/lender rules as submit.
/// B0 is a complete actual PARKED untagged batch, never a synthetic new tag.
/// No Native caller/ARM/enable/dispatch hook is wired by this export.
#[no_mangle]
pub unsafe extern "C" fn external_desktop_stage_seal_input_epoch(c: *mut Context, a: *const AuthorityWitness,
        l: *const InputLive, handle: u64, s: *const InputStage, b: *const InputBatch,
        o: *mut ResultValue) -> u8 {
    if s.is_null() || b.is_null() { return 0; }
    // SAFETY: The native caller lends a serialized context, the exact live authority witness and initialized inputs; invoke does not retain their borrows.
    unsafe { invoke(c, a, l, o, |owner, authority, live| {
        with_stage(&*s, |stage| with_batch(&*b, |batch|
            owner.call(Operation::Seal(handle, stage, batch), authority, live)))
    }) }
}
/// # Safety
/// Non-null pointers/spans must obey the private header's initialized readable
/// memory, alignment, lifetime and exclusive context/output serialization rules.
/// Authority must name the exact live Rust lender envelope for this whole call.
#[no_mangle]
pub unsafe extern "C" fn external_desktop_stage_submit(
    c: *mut Context,
    a: *const AuthorityWitness,
    l: *const InputLive,
    s: *const InputStage,
    o: *mut ResultValue,
) -> u8 {
    if s.is_null() {
        return 0;
    }
    // SAFETY: The native caller lends a serialized context, the exact live authority witness and initialized inputs; invoke does not retain their borrows.
    unsafe {
        invoke(c, a, l, o, |owner, authority, live| {
            with_stage(&*s, |stage| {
                owner.call(Operation::Stage(stage), authority, live)
            })
        })
    }
}
/// # Safety
/// Non-null pointers/spans must obey the private header's initialized readable
/// memory, alignment, lifetime and exclusive context/output serialization rules.
/// Authority must name the exact live Rust lender envelope for this whole call.
#[no_mangle]
pub unsafe extern "C" fn external_desktop_stage_observe(
    c: *mut Context,
    a: *const AuthorityWitness,
    l: *const InputLive,
    k: Key,
    b: *const InputBatch,
    o: *mut ResultValue,
) -> u8 {
    if b.is_null() {
        return 0;
    }
    // SAFETY: The native caller lends a serialized context, the exact live authority witness and initialized inputs; invoke does not retain their borrows.
    unsafe {
        invoke(c, a, l, o, |owner, authority, live| {
            with_batch(&*b, |batch| {
                owner.call(Operation::Observe(k.value(), batch), authority, live)
            })
        })
    }
}
/// # Safety
/// Non-null pointers/spans must obey the private header's initialized readable
/// memory, alignment, lifetime and exclusive context/output serialization rules.
/// Authority must name the exact live Rust lender envelope for this whole call.
#[no_mangle]
pub unsafe extern "C" fn external_desktop_stage_progress(
    c: *mut Context,
    a: *const AuthorityWitness,
    l: *const InputLive,
    o: *mut ResultValue,
) -> u8 {
    // SAFETY: The native caller lends a serialized context, the exact live authority witness and initialized inputs; invoke does not retain their borrows.
    unsafe {
        invoke(c, a, l, o, |owner, authority, live| {
            owner.call(Operation::Progress, authority, live)
        })
    }
}
/// # Safety
/// Non-null pointers/spans must obey the private header's initialized readable
/// memory, alignment, lifetime and exclusive context/output serialization rules.
/// Authority must name the exact live Rust lender envelope for this whole call.
#[no_mangle]
pub unsafe extern "C" fn external_desktop_stage_reconcile(
    c: *mut Context,
    a: *const AuthorityWitness,
    l: *const InputLive,
    o: *mut ResultValue,
) -> u8 {
    // SAFETY: The native caller lends a serialized context, the exact live authority witness and initialized inputs; invoke does not retain their borrows.
    unsafe {
        invoke(c, a, l, o, |owner, authority, live| {
            owner.call(Operation::Reconcile, authority, live)
        })
    }
}
/// # Safety
/// Context must be live and exclusively serialized with every other call.
/// Non-null output pointers must be aligned, writable and non-overlapping;
/// keys must name capacity initialized u64 values. Capacity0 permits null keys.
#[no_mangle]
pub unsafe extern "C" fn external_desktop_stage_claim_inventory(c: *const Context, keys: *mut u64,
        capacity: usize, revision: *mut u64, count: *mut usize) -> u8 {
    if c.is_null() || !c.is_aligned()
        || capacity > MAX_CLAIMS || (capacity != 0 && keys.is_null())
        || !keys.is_aligned()
        || revision.is_null() || !revision.is_aligned()
        || count.is_null() || !count.is_aligned() {
        return 0;
    }
    let values = if capacity == 0 { &mut [] } else {
        // SAFETY: The caller lends capacity initialized, exclusively writable key slots; zero capacity uses the empty slice.
        unsafe { std::slice::from_raw_parts_mut(keys, capacity) }
    };
    // SAFETY: The caller serializes access to the live context returned by create; no reference to its owner escapes.
    match unsafe { &*c }.owner.claim_inventory(values) {
        Ok((actual, length)) => {
            // SAFETY: The caller supplies exclusive, aligned, writable output storage for this synchronous result.
            unsafe { revision.write(actual); count.write(length); }
            1
        }
        Err(_) => 0,
    }
}

/// # Safety
/// Non-null context/output pointers must name the exact live, exclusively
/// borrowed Context and aligned writable result, with no concurrent call.
/// This operation requires no AuthorityView, envelope or Live witness.
#[no_mangle]
pub unsafe extern "C" fn external_desktop_stage_revoke(c: *mut Context, g: i64, o: *mut ResultValue) -> u8 {
    if c.is_null() || o.is_null() {
        return 0;
    }
    // No foreign witness/span parsing or incoming copied-value admission.
    // SAFETY: The caller serializes access to the live context returned by create; no reference to its owner escapes.
    match unsafe { (*c).owner.revoke(g) } {
        Ok(value) => {
            // SAFETY: The caller supplies exclusive, aligned, writable output storage for this synchronous result.
            unsafe { o.write(result(value)) };
            1
        }
        Err(_) => 0,
    }
}
/// # Safety
/// Non-null pointers/spans must obey the private header's initialized readable
/// memory, alignment, lifetime and exclusive context/output serialization rules.
/// Authority must name the exact live Rust lender envelope for this whole call.
#[no_mangle]
pub unsafe extern "C" fn external_desktop_stage_route(
    c: *mut Context,
    a: *const AuthorityWitness,
    l: *const InputLive,
    i: *const Identity,
    o: *mut ResultValue,
) -> u8 {
    if i.is_null() {
        return 0;
    }
    // SAFETY: The native caller lends a serialized context, the exact live authority witness and initialized inputs; invoke does not retain their borrows.
    unsafe {
        invoke(c, a, l, o, |owner, authority, live| {
            owner.call(Operation::Route(identity(&*i)?), authority, live)
        })
    }
}
