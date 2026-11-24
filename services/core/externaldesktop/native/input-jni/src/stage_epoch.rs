//! Private InputDispatcher-owned submission bookkeeping, NOT stage authority.
//! Ordinals are monotonic only inside this owner incarnation. They are not a
//! persistent/global key: exact NativeImpl + frame identity is ALSO mandatory
//! at every local-service/JNI call, and an old SF tag can never reconstruct one.
use super::stage_authority::WmsLeaseView;
use std::sync::atomic::{AtomicU64, Ordering};
use external_desktop_broker_core::native_frame::{validate_snapshot, MAX_DISPLAYS};
use external_desktop_broker_core::native_wire::{decode_snapshot, CURRENT_HEADER, DISPLAY_ROW};

// Lifetime discriminator only, not an Authority, lease, IPC handle or map.
// Never wraps/reuses within this process; restarts require the Java owner fence.
static NEXT_OWNER: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(C)]
pub struct EpochTicket {
    owner: u64,
    epoch: i64,
    generation: i64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Scope {
    uid: i32,
    user: i32,
    generation: i64,
    count: usize,
    tokens: [i64; MAX_DISPLAYS],
}

#[derive(Clone, Copy, Debug, Default)]
struct Submission {
    serial: i64,
    committed: bool,
    reported: bool,
}

struct Pending {
    ticket: EpochTicket,
    scope: Scope,
    displays: [Submission; MAX_DISPLAYS],
}

pub struct EpochOwner {
    incarnation: u64,
    last_mark: i64,
    pending: Option<Pending>,
    reserved: Option<Pending>,
}

impl EpochOwner {
    fn new(incarnation: u64, born: i64) -> Option<Self> {
        (incarnation > 0 && incarnation <= i64::MAX as u64 && born > 0 && born < i64::MAX)
            .then_some(Self {
                incarnation,
                last_mark: born,
                pending: None,
                reserved: None,
            })
    }

    fn reserve(&mut self, now: i64, scope: Scope) -> Option<EpochTicket> {
        // Equal/backward/overflow refuses. Never increment/fallback to client
        // request, display serial, vsyncId or a synthetic future clock value.
        if now <= self.last_mark
            || now == i64::MAX
            || scope.count == 0
            || scope.count > MAX_DISPLAYS
            || scope.uid < 0
            || scope.user < 0
            || scope.generation <= 0
            || scope.tokens[..scope.count].iter().any(|v| *v <= 0)
            || scope.tokens[..scope.count]
                .iter()
                .enumerate()
                .any(|(i, v)| scope.tokens[..i].contains(v))
        {
            return None;
        }
        self.last_mark = now; // Burn even if later WMS validation/submission fails.
        let ticket = EpochTicket {
            owner: self.incarnation,
            epoch: now,
            generation: scope.generation,
        };
        // This replaces only INERT bookkeeping, never native lifetime claims,
        // a StageMachine publication, event queues or release-tail tombstones.
        // At most ONE unsubmitted reservation plus ONE submitted bookkeeping
        // record. A failed WMS postcheck must not overwrite an older submission.
        self.reserved = Some(Pending {
            ticket,
            scope,
            displays: [Submission::default(); MAX_DISPLAYS],
        });
        Some(ticket)
    }

    fn current(&mut self, ticket: EpochTicket, scope: Scope) -> Option<&mut Pending> {
        let pending = self.pending.as_mut()?;
        (ticket.owner == self.incarnation && pending.ticket == ticket && pending.scope == scope)
            .then_some(pending)
    }

    fn begin(&mut self, ticket: EpochTicket, scope: Scope, token: i64, serial: i64) -> bool {
        if self
            .reserved
            .as_ref()
            .is_some_and(|p| p.ticket == ticket && p.scope == scope)
        {
            let reserved = self.reserved.as_ref().unwrap();
            let Some(index) = scope.tokens[..scope.count].iter().position(|v| *v == token) else {
                return false;
            };
            if serial <= 0 || serial <= reserved.displays[index].serial {
                return false;
            }
            self.pending = self.reserved.take();
        }
        let Some(pending) = self.current(ticket, scope) else {
            return false;
        };
        let Some(index) = scope.tokens[..scope.count].iter().position(|v| *v == token) else {
            return false;
        };
        if serial <= 0 || serial <= pending.displays[index].serial {
            return false;
        }
        pending.displays[index] = Submission {
            serial,
            committed: false,
            reported: false,
        };
        true
    }

    fn note(
        &mut self,
        ticket: EpochTicket,
        scope: Scope,
        token: i64,
        serial: i64,
        input: bool,
    ) -> bool {
        let Some(pending) = self.current(ticket, scope) else {
            return false;
        };
        let Some(index) = scope.tokens[..scope.count].iter().position(|v| *v == token) else {
            return false;
        };
        let submission = &mut pending.displays[index];
        if serial <= 0 || submission.serial != serial {
            return false;
        }
        if input {
            if !submission.reported {
                submission.reported = true;
            }
        } else if !submission.committed {
            submission.committed = true;
        }
        // A reported ACK is NOT a full WindowInfos batch or an applied proof.
        true
    }

    fn close(&mut self, ticket: EpochTicket) -> bool {
        if ticket.owner == self.incarnation
            && self.reserved.as_ref().is_some_and(|p| p.ticket == ticket)
        {
            self.reserved = None;
            return true;
        }
        if ticket.owner != self.incarnation
            || self.pending.as_ref().is_none_or(|p| p.ticket != ticket)
        {
            return false;
        }
        self.pending = None; // Does not release any root/window/stream claims.
        true
    }

    fn invalidate(&mut self, ticket: EpochTicket, token: i64, serial: i64) -> bool {
        let pending = if self.reserved.as_ref().is_some_and(|p| p.ticket == ticket) {
            self.reserved.as_mut()
        } else {
            self.pending.as_mut()
        };
        let Some(pending) = pending else { return false };
        if ticket.owner != self.incarnation || pending.ticket != ticket {
            return false;
        }
        let Some(index) = pending.scope.tokens[..pending.scope.count]
            .iter()
            .position(|v| *v == token)
        else {
            return false;
        };
        if serial <= 0 || serial <= pending.displays[index].serial {
            return false;
        }
        pending.displays[index] = Submission {
            serial,
            committed: false,
            reported: false,
        };
        true
    }
}

unsafe fn context<'a>(raw: *mut EpochOwner) -> Option<&'a mut EpochOwner> {
    if raw.is_null() || !raw.is_aligned() {
        return None;
    }
    // SAFETY: The dispatcher owns this live context and holds its mutex, excluding concurrent references for this call.
    Some(unsafe { &mut *raw })
}

unsafe fn scope(raw: *const WmsLeaseView) -> Option<Scope> {
    if raw.is_null() || !raw.is_aligned() {
        return None;
    }
    // SAFETY: The caller keeps the aligned, initialized input record immutable throughout the call; the pointer was checked above.
    let value = unsafe { &*raw };
    // SAFETY: The native caller keeps the topology span initialized and immutable until return; read checks the size and alignment.
    let words = unsafe {
        value
            .topology_snapshot
            .read(CURRENT_HEADER + MAX_DISPLAYS * DISPLAY_ROW)
    }?;
    let decoded = decode_snapshot(words)?;
    let snapshot = decoded.snapshot();
    if !validate_snapshot(&snapshot)
        || !snapshot.tasks.is_empty()
        || snapshot.generation != value.generation
    {
        return None;
    }
    let mut tokens = [0; MAX_DISPLAYS];
    for (i, display) in snapshot.topology.displays.iter().enumerate() {
        tokens[i] = display.token;
    }
    Some(Scope {
        uid: value.expected_client_uid,
        user: value.user,
        generation: value.generation,
        count: snapshot.topology.displays.len(),
        tokens,
    })
}

/// Creates bookkeeping owned by ONE actual native owner, never an authority.
#[no_mangle]
pub extern "C" fn external_desktop_input_epoch_create(now: i64) -> *mut EpochOwner {
    let id = NEXT_OWNER
        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |v| {
            (v < i64::MAX as u64).then(|| v + 1)
        })
        .ok();
    id.and_then(|id| EpochOwner::new(id, now))
        .map_or(std::ptr::null_mut(), |v| Box::into_raw(Box::new(v)))
}

/// # Safety
/// Sole owner destroys the exact live pointer once, after serialized calls end.
#[no_mangle]
pub unsafe extern "C" fn external_desktop_input_epoch_destroy(raw: *mut EpochOwner) {
    if !raw.is_null() {
        // SAFETY: Destroy takes sole ownership of the exact pointer returned by create, once, after all outstanding borrows end.
        drop(unsafe { Box::from_raw(raw) });
    }
}

/// # Safety
/// All pointers are live, aligned TCB-owned storage for this synchronous call.
/// Dispatcher mLock serializes context; call ONLY inside the actual borrowed
/// authority callback. No envelope, view or Java pointer is retained.
#[no_mangle]
pub unsafe extern "C" fn external_desktop_input_epoch_reserve(
    raw: *mut EpochOwner,
    now: i64,
    view: *const WmsLeaseView,
    out: *mut EpochTicket,
) -> u8 {
    if out.is_null() || !out.is_aligned() {
        return 0;
    }
    // SAFETY: The dispatcher serializes the live owner; the same callback keeps the separate immutable lease view and its spans alive.
    let (Some(owner), Some(scope)) = (unsafe { (context(raw), scope(view)) }) else {
        return 0;
    };
    let Some(ticket) = owner.reserve(now, scope) else {
        return 0;
    };
    // SAFETY: The caller supplies exclusive, aligned, writable output storage for this synchronous result.
    unsafe { out.write(ticket) };
    1
}

/// # Safety
/// Same exact owner/memory/serialization/fresh-authority contract as reserve.
/// The exact Java NativeImpl/frame fence must already have passed at JNI.
#[no_mangle]
pub unsafe extern "C" fn external_desktop_input_epoch_begin(
    raw: *mut EpochOwner,
    view: *const WmsLeaseView,
    ticket: EpochTicket,
    token: i64,
    serial: i64,
) -> u8 {
    // SAFETY: The dispatcher serializes the live owner; the same callback keeps the separate immutable lease view and its spans alive.
    let (Some(owner), Some(scope)) = (unsafe { (context(raw), scope(view)) }) else {
        return 0;
    };
    owner.begin(ticket, scope, token, serial) as u8
}

/// # Safety
/// Same reserve contract; input must be strict0/1 from the real commit/reported
/// listener bound to the exact frame, display object and submission serial.
#[no_mangle]
pub unsafe extern "C" fn external_desktop_input_epoch_note(
    raw: *mut EpochOwner,
    view: *const WmsLeaseView,
    ticket: EpochTicket,
    token: i64,
    serial: i64,
    input: u8,
) -> u8 {
    if input > 1 {
        return 0;
    }
    // SAFETY: The dispatcher serializes the live owner; the same callback keeps the separate immutable lease view and its spans alive.
    let (Some(owner), Some(scope)) = (unsafe { (context(raw), scope(view)) }) else {
        return 0;
    };
    owner.note(ticket, scope, token, serial, input == 1) as u8
}

/// # Safety
/// Exact owner + Java NativeImpl/frame identity is mandatory, but terminal
/// close intentionally needs NO Live/authority/view/copy budget. No claim drain.
#[no_mangle]
pub unsafe extern "C" fn external_desktop_input_epoch_close(raw: *mut EpochOwner, ticket: EpochTicket) -> u8 {
    // SAFETY: The dispatcher owns this live context and holds its mutex, excluding concurrent references for this call.
    unsafe { context(raw) }.is_some_and(|owner| owner.close(ticket)) as u8
}

/// # Safety
/// Same exact owner/frame/serialized-memory contract as terminal close. This
/// fences a real invalidated submission, without requiring a surviving view.
#[no_mangle]
pub unsafe extern "C" fn external_desktop_input_epoch_invalidate(
    raw: *mut EpochOwner,
    ticket: EpochTicket,
    token: i64,
    serial: i64,
) -> u8 {
    // SAFETY: The dispatcher owns this live context and holds its mutex, excluding concurrent references for this call.
    unsafe { context(raw) }.is_some_and(|owner| owner.invalidate(ticket, token, serial)) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    fn scope(generation: i64) -> Scope {
        let mut tokens = [0; MAX_DISPLAYS];
        tokens[0] = 100;
        tokens[1] = 200;
        Scope {
            uid: 10152,
            user: 0,
            generation,
            count: 2,
            tokens,
        }
    }
    #[test]
    fn equal_backward_overflow_and_burned_marks_refuse() {
        let mut owner = EpochOwner::new(1, 100).unwrap();
        assert!(owner.reserve(100, scope(42)).is_none());
        assert!(owner.reserve(99, scope(42)).is_none());
        assert!(owner.reserve(i64::MAX, scope(42)).is_none());
        let first = owner.reserve(101, scope(42)).unwrap();
        assert!(owner.close(first));
        assert!(owner.reserve(101, scope(43)).is_none());
        assert!(owner.reserve(102, scope(43)).is_some());
    }
    #[test]
    fn exact_incarnation_even_when_clock_epoch_and_generation_repeat() {
        let mut old = EpochOwner::new(1, 100).unwrap();
        let mut fresh = EpochOwner::new(2, 100).unwrap();
        let a = old.reserve(101, scope(42)).unwrap();
        let b = fresh.reserve(101, scope(42)).unwrap();
        assert_eq!(a.epoch, b.epoch);
        assert!(!fresh.begin(a, scope(42), 100, 1));
        assert!(!fresh.note(a, scope(42), 100, 1, false));
        assert!(!fresh.close(a));
        assert!(fresh.begin(b, scope(42), 100, 1));
    }
    #[test]
    fn exact_scope_serial_and_independent_commit_report_bits() {
        let mut owner = EpochOwner::new(3, 100).unwrap();
        let ticket = owner.reserve(101, scope(42)).unwrap();
        assert!(!owner.note(ticket, scope(42), 100, 1, false));
        assert!(owner.begin(ticket, scope(42), 100, 1));
        assert!(owner.note(ticket, scope(42), 100, 1, true));
        assert!(!owner.pending.as_ref().unwrap().displays[0].committed);
        assert!(owner.note(ticket, scope(42), 100, 1, false));
        assert!(!owner.begin(ticket, scope(42), 100, 1));
        assert!(owner.begin(ticket, scope(42), 100, 2));
        assert!(!owner.note(ticket, scope(42), 100, 1, false));
        assert!(!owner.pending.as_ref().unwrap().displays[0].reported);
        let mut foreign = scope(42);
        foreign.uid += 1;
        assert!(!owner.note(ticket, foreign, 100, 2, false));
        assert!(!owner.note(ticket, scope(43), 100, 2, false));
        assert!(!owner.begin(ticket, scope(42), 999, 1));
        assert!(!owner.begin(ticket, scope(42), 100, 0));
        assert!(owner.invalidate(ticket, 100, 3));
        assert!(!owner.note(ticket, scope(42), 100, 2, true));
        assert!(!owner.begin(ticket, scope(42), 100, 3));
        assert!(owner.begin(ticket, scope(42), 100, 4));
    }
    #[test]
    fn bounded_replacement_never_reuses_or_accepts_old_ticket() {
        let mut owner = EpochOwner::new(4, 100).unwrap();
        let a = owner.reserve(101, scope(42)).unwrap();
        let b = owner.reserve(102, scope(43)).unwrap();
        assert!(!owner.begin(a, scope(42), 100, 2));
        assert!(!owner.close(a));
        assert!(owner.begin(b, scope(43), 100, 1));
        let mut bad = scope(43);
        bad.count = MAX_DISPLAYS + 1;
        assert!(owner.reserve(103, bad).is_none());
        bad = scope(43);
        bad.tokens[1] = bad.tokens[0];
        assert!(owner.reserve(103, bad).is_none());
        assert!(owner.close(b));
        assert!(owner.reserve(103, scope(43)).is_some());
    }
    #[test]
    fn unsubmitted_or_failed_successor_does_not_destroy_old_submission() {
        let mut owner = EpochOwner::new(5, 100).unwrap();
        let old = owner.reserve(101, scope(42)).unwrap();
        assert!(owner.begin(old, scope(42), 100, 1));
        let rejected = owner.reserve(102, scope(43)).unwrap();
        assert!(owner.note(old, scope(42), 100, 1, false));
        assert!(owner.close(rejected));
        assert!(owner.note(old, scope(42), 100, 1, true));
    }
}
