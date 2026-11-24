#pragma once
/* PRIVATE, default-off, same-build C++/Rust ABI. NOT Binder/SDK/public wire.
 * The shared Rust lender owns an EXACT private AuthorityBorrow stack envelope
 * containing a borrowed AuthorityView for the WHOLE synchronous C++ call.
 * ExternalDesktopStageAuthority is only its opaque address, NEVER an actual ZST object
 * or arbitrary concrete Authority pointee. Neither envelope nor view may be
 * retained, invented by C, or used asynchronously. No C issuer exists.
 * All input spans name initialized readable native memory for the call only.
 * Context copies every retained value; it never retains this witness or a span.
 * Context/output are exclusively borrowed for the call. Destroy only when no
 * call is in flight. No input admission/transaction/publication hook is wired.
 */
#include <stddef.h>
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif
typedef struct ExternalDesktopStageContext ExternalDesktopStageContext;
typedef struct ExternalDesktopStageAuthority ExternalDesktopStageAuthority;
typedef struct { const int64_t *data; size_t len; } WsLongs;
typedef struct { const uint32_t *data; size_t len; } WsRoots;
typedef struct { const uint8_t *data; size_t len; } WsBytes;
typedef struct { int32_t left,top,right,bottom; } WsRect;
typedef struct { const WsRect *data; size_t len; } WsRects;
typedef struct { int64_t generation,atlas,geometry,epoch; } WsKey;
typedef struct { int64_t token; uint64_t incarnation; } WsEndpoint;
typedef struct { int64_t token; int32_t x,y; } WsOrigin;
typedef struct { WsEndpoint source,destination; uint32_t edge; int32_t start,end; } WsSeam;
enum WsEdge { WS_LEFT,WS_RIGHT,WS_TOP,WS_BOTTOM };
/* Exact independently observed stock facts, never merged-drop subtraction.
 * candidate is a conservative static genuine-receiver candidate, NOT event
 * dispatch eligibility or SF visibility. False can exclude a live receiver;
 * structural rows use0. WS_VALID still requires all native Android per-event
 * selection/enqueue/dispatch/focus checks. Same-build private source change:
 * rebuild both Rust roles and native callers with this header together. */
typedef struct { uint32_t input_config,drop_mode; uint8_t candidate; } WsStock;
typedef struct { uint64_t key; int64_t task,owner_display,destination_display; WsRect source_rect,destination_rect;
    uint8_t input; int32_t z; WsEndpoint source,destination; WsRoots roots; uint64_t root_claim; } WsReplica;
/* Geometry values from the SAME admitted Rust proof; never native keys. */
typedef struct { int64_t task,owner_display,destination_display; WsRect source_rect,destination_rect;
    uint8_t input; int32_t z; } WsPresentation;
typedef struct { uint64_t child,presentation; float transform[6]; WsRect crop; WsRects region; WsStock stock; } WsBinding;
/* Stable claim kind2 uses lifetime/window/source_layer/destination/root_claim;
 * channel and client MUST be zero. Only retained C++ witnesses issue claims. */
typedef struct { uint64_t claim,presentation; float transform[6]; WsRect crop; WsRects region;
    WsStock stock; uint8_t snapshot_can_receive_input; } WsStructuralBinding;
/* Exact complete-batch participation. Absence never retires a WMS child or its
 * identities. Emitted client-token/non-channel rows are NOT structural/absent.
 * PRIVATE same-build ABI change: native and both Rust roles rebuild together. */
enum WsChildParticipation { WS_CHILD_RECEIVER,WS_CHILD_NO_EXPORTED_ROW };
typedef struct { int64_t task; uint64_t child; uint32_t layer; uint64_t channel,client;
    uint32_t participation; } WsChild;
typedef struct { int64_t token; uint64_t incarnation; uint8_t rotation; } WsOutput;
enum WsClaimKind { WS_ROOT_CLAIM,WS_WINDOW_CLAIM,WS_STRUCTURAL_CLAIM };
typedef struct { uint64_t key; int64_t generation; uint32_t kind; uint64_t lifetime; uint32_t root_id;
    WsEndpoint source,destination; WsRoots roots; int32_t window_id; uint32_t source_layer;
    uint64_t channel,client,root_claim; } WsClaim;
typedef struct { WsClaim claim; uint8_t object_retired; uint64_t removal_fence; int64_t reported_sequence;
    uint8_t submissions_fenced,all_epoch_tails_drained; } WsRelease;
typedef struct { int32_t id; uint64_t lifetime,channel,client; WsEndpoint destination; uint8_t has_tag;
    WsKey tag; uint64_t presentation; uint8_t has_lineage; uint32_t source_layer; WsRoots roots; } WsIdentity;
typedef struct { WsIdentity identity; float transform[6]; WsRect crop; WsRects region; WsStock stock; uint8_t external_desktop_drop; } WsWindow;
typedef struct { int32_t id; uint64_t lifetime; WsEndpoint destination; uint8_t has_tag;
    WsKey tag; uint64_t presentation; uint8_t has_lineage; uint32_t source_layer; WsRoots roots; } WsStructuralIdentity;
typedef struct { WsStructuralIdentity identity; float transform[6]; WsRect crop; WsRects region; WsStock stock;
    /* SF snapshot_can_receive_input is visibility-like, NOT a channel predicate. */
    uint8_t snapshot_can_receive_input,has_input_token,has_client_token,external_desktop_drop; } WsStructural;
#define WS_SPAN(name,type) typedef struct { const type *data; size_t len; } name
WS_SPAN(WsOrigins,WsOrigin); WS_SPAN(WsSeams,WsSeam); WS_SPAN(WsReplicas,WsReplica);
WS_SPAN(WsBindings,WsBinding); WS_SPAN(WsChildren,WsChild); WS_SPAN(WsOutputs,WsOutput);
WS_SPAN(WsStructuralBindings,WsStructuralBinding); WS_SPAN(WsStructurals,WsStructural);
WS_SPAN(WsClaims,WsClaim); WS_SPAN(WsReleases,WsRelease); WS_SPAN(WsWindows,WsWindow);
WS_SPAN(WsClaimKeys,uint64_t);
#undef WS_SPAN
/* Retirement-only TCB input: independently joined actual complete publication,
 * lifetime-key presence, removal, object/group destruction and all-epoch tails.
 * NOT a Live, lease, scalar issuer or permission to clear input/drop state.
 * Context keeps a bounded owned registry after the desktop lease is gone. */
typedef struct { int64_t reported_sequence; uint64_t publication_serial,main_thread_pass;
    uint8_t complete; WsClaimKeys present_claim_keys; uint64_t registry_revision;
    WsClaims claims; WsReleases releases; } WsRetirement;
typedef struct { WsKey key; int64_t lease_generation; int32_t lease_uid,lease_user; int64_t expires_at;
    WsLongs current,desired; WsOrigins origins; WsReplicas replicas; WsBindings bindings; WsSeams seams; WsStructuralBindings structural_bindings; } WsStage;
typedef struct { int32_t uid,user; WsBytes package_name; uint8_t signer[32],shared_uid;
    int32_t active_user; uint8_t enabled,locked; int64_t now;
    /* Reuse the existing native_wire snapshot/frame scalar codec exactly.
     * environment_snapshot must contain zero Tasks; current is independent. */
    WsLongs environment_snapshot,current; WsOutputs outputs; WsChildren children;
    uint8_t prepared; WsKey prepared_key; WsLongs prepared_desired; WsOrigins prepared_origins; WsSeams prepared_seams;
    uint8_t applied; WsKey applied_key; int64_t reported_sequence; WsOrigins applied_origins; WsSeams applied_seams;
    uint8_t removal_committed_and_reported; uint64_t registry_revision; WsClaims claims; WsReleases releases; } WsLive;
typedef struct { int64_t sequence,observed_at; uint8_t complete; WsWindows windows; WsStructurals structurals; } WsBatch;
/* PRIVATE pre-apply subset: no invented children/claims/SF epoch or Live.
 * current and desired.base_revision remain the original admitted values. */
typedef struct { int32_t uid,user; WsBytes package_name; uint8_t signer[32],shared_uid;
    int32_t active_user; uint8_t enabled,locked; int64_t now;
    int64_t atlas_revision,lease_generation; int32_t lease_uid,lease_user; int64_t expires_at;
    WsLongs environment_snapshot,current,desired; WsOutputs outputs; WsOrigins origins; WsSeams seams;
    /* Independent current endpoint observation, never the proposed table. */
    WsOutputs observed_outputs; } WsIntent;
enum WsPhase { WS_EMPTY,WS_PENDING_DROP,WS_PENDING_ENABLED,WS_ACTIVE,WS_ACTIVE_BLOCKED,WS_REVOKED };
enum WsTransition { WS_NO_TRANSITION,WS_ENABLE_OWNED_DROP,WS_ACTIVATED,WS_REFRESHED };
enum WsRefusal { WS_NO_REFUSAL,WS_INVALID,WS_OVERFLOW,WS_STALE,WS_REFUSED_REVOKED,WS_INCOMPLETE,
    WS_AMBIGUOUS,WS_FOREIGN,WS_NOT_DROPPED,WS_NOT_ENABLED,WS_RECREATED,WS_GEOMETRY_CHANGED,WS_CLAIMS_CHANGED };
enum WsRoute { WS_NO_ROUTE,WS_ORDINARY,WS_BLOCKED,WS_VALID };
typedef struct { uint32_t phase,transition,refusal,route; uint8_t has_active,has_pending,revoked;
    WsKey active,pending,transition_key; uint64_t intent_handle; } WsResult;
ExternalDesktopStageContext *external_desktop_stage_create(void);
void external_desktop_stage_destroy(ExternalDesktopStageContext *);
/* PRIVATE same-build successor export. Structural row validation ONLY, no
 * authority/issuer/activation. Deep-copies bounded rows/roots for this call.
 * Both experimental Rust roles and this header MUST rebuild together. */
uint8_t external_desktop_stage_validate_claim_registry(uint64_t revision,WsClaims);
uint8_t external_desktop_stage_retire_claims(ExternalDesktopStageContext*,const WsRetirement*,WsResult*);
/* Exact accepted registry readback, not native-prepared/unexposed rows. No
 * authority/Live/state change. All output buffers stay untouched on failure;
 * capacity is bounded by the same MAX_CLAIMS. Revision0/count0 means the core
 * has never retained a registry, not permission to discard native history. */
uint8_t external_desktop_stage_claim_inventory(const ExternalDesktopStageContext*,uint64_t*,size_t,uint64_t*,size_t*);
/* Return1 means the existing core ran AND all state was checkpointed, including
 * Refusal. Return0 means boundary/copy failure; no activation or handling of
 * the current full batch may be inferred. Native routes must remain blocked.
 * Dedicated revoke needs NO fresh/available authority or Live input. */
uint8_t external_desktop_stage_submit(ExternalDesktopStageContext*,const ExternalDesktopStageAuthority*,const WsLive*,const WsStage*,WsResult*);
/* Same-build successor: rebuild both Rust roles AND native callers together.
 * Handle is Context-issued; zero/foreign/stale handle cannot seal. No public
 * SDK/capability, Task apply, owned-clear, native dispatch or ACK is added.
 * B0 must come from exact real owned-origin NativeRootFacts/current claims;
 * old tagged B2 is not a new B0. Native re-PARK/tag clearing remains unwired. */
uint8_t external_desktop_stage_admit_intent(ExternalDesktopStageContext*,const ExternalDesktopStageAuthority*,const WsIntent*,WsResult*);
/* Explicit same-handle renewal of EXACTLY unchanged geometry, before expiry.
 * The fresh authority must cover the later deadline. Retained old input stays
 * blocked until a new untagged B0/higher epoch completes B1/B2. No lease renewal,
 * Task mutation, public capability or expiry-only reactivation is performed. */
uint8_t external_desktop_stage_renew_intent(ExternalDesktopStageContext*,const ExternalDesktopStageAuthority*,const WsIntent*,uint64_t,WsResult*);
/* Readback ONLY. observation's environment/caller/observed_outputs/now are
 * freshly lent; its proposed geometry is NOT used to derive the result.
 * No output buffer is written on refusal/insufficient capacity. Both Rust
 * roles and native callers MUST rebuild this same-build successor together. */
uint8_t external_desktop_stage_intent_plan(ExternalDesktopStageContext*,const ExternalDesktopStageAuthority*,const WsIntent*,uint64_t,
    WsPresentation*,size_t,size_t*,WsResult*);
uint8_t external_desktop_stage_seal_input_epoch(ExternalDesktopStageContext*,const ExternalDesktopStageAuthority*,const WsLive*,uint64_t,const WsStage*,const WsBatch*,WsResult*);
uint8_t external_desktop_stage_observe(ExternalDesktopStageContext*,const ExternalDesktopStageAuthority*,const WsLive*,WsKey,const WsBatch*,WsResult*);
uint8_t external_desktop_stage_progress(ExternalDesktopStageContext*,const ExternalDesktopStageAuthority*,const WsLive*,WsResult*);
uint8_t external_desktop_stage_reconcile(ExternalDesktopStageContext*,const ExternalDesktopStageAuthority*,const WsLive*,WsResult*);
uint8_t external_desktop_stage_revoke(ExternalDesktopStageContext*,int64_t,WsResult*);
uint8_t external_desktop_stage_route(ExternalDesktopStageContext*,const ExternalDesktopStageAuthority*,const WsLive*,const WsIdentity*,WsResult*);
#ifdef __cplusplus
}
#endif
