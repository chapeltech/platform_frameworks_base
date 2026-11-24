#pragma once
/* PRIVATE same-build system_server TCB interface, default-off. Not JNI/Binder
 * authentication, an issuer, a new public protocol, or a retained capability.
 * WMS resolves ALL values under its global lock using authenticated Session UID.
 * JNI copies them into stack storage; the native dispatcher locks mLock BEFORE
 * entering Rust. Rust borrows existing UI_CLAIMS and lends its exact shared
 * AuthorityView envelope only for this synchronous callback. The callback must
 * acquire NO locks, call NO JNI/WM/UI-claim operations, and retain NO pointer.
 * Readable initialized input spans and callback/userdata lifetime are TCB duties.
 * Neither receipt nor a successful borrow activates a stage or changes input.
 */
#include <stddef.h>
#include <stdint.h>
#include <external_desktop_native_stage.h>
#ifdef __cplusplus
extern "C" {
#endif
typedef struct ExternalDesktopStageLeaseView {
    int32_t expected_client_uid;
    int32_t user;
    int64_t generation;
    int64_t observed_at;
    uint8_t signer[32];
    /* Existing native_wire snapshot: ZERO tasks, complete WMS-resolved roster.
     * Display tokens are exact UI lease incarnations, not raw Surface pointers.
     * The revision is the existing validated frame revision, NOT a new epoch. */
    WsLongs topology_snapshot;
    WsLongs expires_by_display;
} ExternalDesktopStageLeaseView;
typedef uint8_t (*ExternalDesktopStageBorrowCallback)(void*, const ExternalDesktopStageAuthority*);
/* Actual native CLOCK_BOOTTIME milliseconds, same clock as elapsedRealtime.
 * Must acquire no lock/call JNI; used AFTER claims lock and on every owns(). */
typedef int64_t (*ExternalDesktopStageBorrowClock)(void);
uint8_t external_desktop_input_with_wms_authority(const ExternalDesktopStageLeaseView*, void*,
                                     ExternalDesktopStageBorrowClock, ExternalDesktopStageBorrowCallback);
/* INERT submission bookkeeping owned by the real dispatcher, not Authority.
 * All calls are serialized by its mLock. Reserve/begin/note occur ONLY inside
 * the fresh authority callback above; no pointer/envelope is retained. Exact
 * NativeImpl AND LayerFrame object identity must independently pass at JNI.
 * Incarnation is process-local; neither it nor scalar epoch may be restored
 * from disk, IPC, an SF tag, client request, display serial or vsyncId.
 * A new native process/boot has a different Java owner-object domain. A future
 * active StageKey must explicitly carry that domain, never infer persistence.
 */
typedef struct ExternalDesktopStageEpochOwner ExternalDesktopStageEpochOwner;
typedef struct ExternalDesktopStageEpochTicket {
    uint64_t owner;
    int64_t epoch;
    int64_t generation;
} ExternalDesktopStageEpochTicket;
ExternalDesktopStageEpochOwner* external_desktop_input_epoch_create(int64_t boottime_ns);
void external_desktop_input_epoch_destroy(ExternalDesktopStageEpochOwner*);
uint8_t external_desktop_input_epoch_reserve(ExternalDesktopStageEpochOwner*, int64_t boottime_ns,
                                const ExternalDesktopStageLeaseView*, ExternalDesktopStageEpochTicket*);
uint8_t external_desktop_input_epoch_begin(ExternalDesktopStageEpochOwner*, const ExternalDesktopStageLeaseView*,
                              ExternalDesktopStageEpochTicket, int64_t display_token, int64_t serial);
uint8_t external_desktop_input_epoch_note(ExternalDesktopStageEpochOwner*, const ExternalDesktopStageLeaseView*,
                             ExternalDesktopStageEpochTicket, int64_t display_token, int64_t serial,
                             uint8_t input_reported);
/* Terminal bookkeeping close bypasses missing/expired view, but NEVER either
 * exact owner/frame identity fence. It does not release any lifetime claims. */
uint8_t external_desktop_input_epoch_close(ExternalDesktopStageEpochOwner*, ExternalDesktopStageEpochTicket);
uint8_t external_desktop_input_epoch_invalidate(ExternalDesktopStageEpochOwner*, ExternalDesktopStageEpochTicket,
                                   int64_t display_token, int64_t serial);
#ifdef __cplusplus
}
#endif
