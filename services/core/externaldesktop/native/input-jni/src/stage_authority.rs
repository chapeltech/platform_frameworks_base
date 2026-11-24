//! Private synchronous WMS lender for THIS system_server provider only.
//! No SystemUI AUTHORITY, new Authority/open/renew, registry or retained witness.
use std::{ffi::c_void, mem, slice};
use external_desktop_broker_core::authority::{Caller, IdentityCheck};
use external_desktop_broker_core::external_ui::{Claims, Lease as UiLease};
use external_desktop_broker_core::native_frame::{validate_snapshot, Topology, MAX_DISPLAYS};
use external_desktop_broker_core::native_stage::AuthorityView;
use external_desktop_broker_core::native_wire::{decode_snapshot, CURRENT_HEADER, DISPLAY_ROW};
use external_desktop_native_stage::ffi::{with_authority_view, AuthorityWitness};

const PACKAGE: &str = "android.externaldesktop.authenticated";
const MAX_TOPOLOGY: usize = CURRENT_HEADER + MAX_DISPLAYS * DISPLAY_ROW;

#[repr(C)]
pub(super) struct Longs {
    data: *const i64,
    len: usize,
}
impl Longs {
    /// Caller supplies initialized readable immutable storage for the call.
    pub(super) unsafe fn read(&self, limit: usize) -> Option<&[i64]> {
        if self.len > limit || self.len.checked_mul(mem::size_of::<i64>())? > isize::MAX as usize {
            return None;
        }
        if self.len == 0 {
            return Some(&[]);
        }
        if self.data.is_null() || !self.data.is_aligned() {
            return None;
        }
        // SAFETY: The caller lends one initialized immutable allocation for the call; the byte bound, alignment and nonempty pointer were checked above.
        Some(unsafe { slice::from_raw_parts(self.data, self.len) })
    }
}

#[repr(C)]
pub struct WmsLeaseView {
    pub(super) expected_client_uid: i32,
    pub(super) user: i32,
    pub(super) generation: i64,
    observed_at: i64,
    signer: [u8; 32],
    pub(super) topology_snapshot: Longs,
    expires_by_display: Longs,
}

// IdentityCheck reuses the existing predicate against the SAME freshly WMS-
// verified signer. This per-call value is not another build pin/issuer/global.
struct BorrowedView<'a> {
    identity: IdentityCheck<'static>,
    claims: &'a Claims,
    expected: &'a [UiLease],
    topology: Topology<'a>,
    uid: i32,
    user: i32,
    generation: i64,
    observed_at: i64,
    clock: &'a dyn Fn() -> i64,
}
impl AuthorityView for BorrowedView<'_> {
    fn allowed(&self, caller: &Caller<'_>, active_user: i32) -> bool {
        active_user == self.user
            && caller.uid == self.uid
            && self.identity.allowed(caller, active_user)
    }
    fn owns(&self, caller: &Caller<'_>, generation: i64, now: i64) -> bool {
        let actual_now = (self.clock)();
        generation == self.generation
            && now >= self.observed_at
            && actual_now >= now
            && self.allowed(caller, self.user)
            && self
                .expected
                .iter()
                .all(|lease| self.claims.borrow_exact_lease(*lease, actual_now).is_some())
    }
    fn covers_until(&self, caller: &Caller<'_>, generation: i64, now: i64, expires_at: i64) -> bool {
        let actual_now = (self.clock)();
        generation == self.generation
            && now >= self.observed_at
            && actual_now >= now
            && expires_at > actual_now
            && self.allowed(caller, self.user)
            && self.expected.iter().all(|lease| {
                self.claims.borrow_exact_lease(*lease, actual_now)
                    .is_some_and(|live| expires_at <= live.expires)
            })
    }
    fn topology(&self) -> Option<Topology<'_>> {
        Some(self.topology)
    }
}

fn lend<R>(
    claims: &Claims,
    value: &WmsLeaseView,
    topology: &[i64],
    expires: &[i64],
    clock: &dyn Fn() -> i64,
    action: impl FnOnce(&dyn AuthorityView) -> R,
) -> Option<R> {
    let observed = decode_snapshot(topology)?;
    let snapshot = observed.snapshot();
    if !validate_snapshot(&snapshot)
        || !snapshot.tasks.is_empty()
        || snapshot.generation != value.generation
        || value.observed_at < 0
        || expires.len() != snapshot.topology.displays.len()
    {
        return None;
    }
    let caller = Caller {
        uid: value.expected_client_uid,
        user_id: value.user,
        package_name: PACKAGE,
        signer_sha256: value.signer,
        shared_uid: false,
    };
    let identity = IdentityCheck::new(PACKAGE, value.signer).ok()?;
    if !identity.allowed(&caller, value.user) {
        return None;
    }
    let mut leases = [UiLease {
        display: -1,
        incarnation: 0,
        user: -1,
        generation: 0,
        expires: 0,
    }; MAX_DISPLAYS];
    let borrowed_at = clock();
    if borrowed_at < value.observed_at {
        return None;
    }
    for (i, display) in snapshot.topology.displays.iter().enumerate() {
        leases[i] = UiLease {
            display: display.display_id,
            incarnation: display.token,
            user: value.user,
            generation: value.generation,
            expires: expires[i],
        };
        claims.borrow_exact_lease(leases[i], borrowed_at)?;
    }
    let view = BorrowedView {
        identity,
        claims,
        expected: &leases[..expires.len()],
        topology: snapshot.topology,
        uid: caller.uid,
        user: value.user,
        generation: value.generation,
        observed_at: value.observed_at,
        clock,
    };
    if !view.owns(&caller, value.generation, value.observed_at) {
        return None;
    }
    Some(action(&view))
}

/// Enter only after the actual dispatcher mLock. The callback may use the exact
/// shared facade, but must NOT acquire a native/WM/UI mutex or retain the borrow.
/// All raw memory remains initialized/readable and immutable until return.
///
/// # Safety
/// value and its spans are trusted native stack storage copied from private
/// WMS/JNI observations, not arbitrary pointers. The callback/userdata remain
/// valid synchronously and obey the header's serialization/no-retention duties.
#[no_mangle]
pub unsafe extern "C" fn external_desktop_input_with_wms_authority(
    value: *const WmsLeaseView,
    userdata: *mut c_void,
    clock: Option<unsafe extern "C" fn() -> i64>,
    callback: Option<unsafe extern "C" fn(*mut c_void, *const AuthorityWitness) -> u8>,
) -> u8 {
    if value.is_null() || !value.is_aligned() {
        return 0;
    }
    let Some(callback) = callback else { return 0 };
    let Some(clock) = clock else { return 0 };
    // SAFETY: The caller keeps the aligned, initialized input record immutable throughout the call; the pointer was checked above.
    let value = unsafe { &*value };
    // SAFETY: The native caller keeps the topology snapshot span initialized and immutable until return; read checks the size and alignment.
    let Some(topology) = (unsafe { value.topology_snapshot.read(MAX_TOPOLOGY) }) else {
        return 0;
    };
    // SAFETY: The native caller keeps the expires by display span initialized and immutable until return; read checks the size and alignment.
    let Some(expires) = (unsafe { value.expires_by_display.read(MAX_DISPLAYS) }) else {
        return 0;
    };
    let Ok(claims) = super::UI_CLAIMS.lock() else {
        return 0;
    };
    // SAFETY: The caller supplies a callable clock for the full duration of the synchronous loan.
    let actual_clock = || unsafe { clock() };
    lend(&claims, value, topology, expires, &actual_clock, |view| {
        // SAFETY: The native callback and its userdata stay valid synchronously; the witness is borrowed only inside with_authority_view.
        with_authority_view(view, |witness| unsafe { callback(userdata, witness) })
    })
    .is_some_and(|result| result == 1) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    fn wire() -> [i64; 14] {
        [42, 10, 2, 1, 0, 100, 2, 0, 0, 1024, 768, 160, 1, 42]
    }
    fn lease() -> UiLease {
        UiLease {
            display: 2,
            incarnation: 100,
            user: 0,
            generation: 42,
            expires: 1000,
        }
    }
    fn value() -> WmsLeaseView {
        WmsLeaseView {
            expected_client_uid: 10152,
            user: 0,
            generation: 42,
            observed_at: 100,
            signer: [0xab; 32],
            topology_snapshot: Longs {
                data: std::ptr::null(),
                len: 0,
            },
            expires_by_display: Longs {
                data: std::ptr::null(),
                len: 0,
            },
        }
    }
    fn claims() -> Claims {
        let mut c = Claims::new();
        assert!(c.renew(lease(), 100, true));
        c
    }
    fn caller() -> Caller<'static> {
        Caller {
            uid: 10152,
            user_id: 0,
            package_name: PACKAGE,
            signer_sha256: [0xab; 32],
            shared_uid: false,
        }
    }
    #[test]
    fn borrows_existing_exact_lease_without_reopening_or_retaining_it() {
        let mut c = claims();
        let v = value();
        let w = wire();
        assert_eq!(
            lend(&c, &v, &w, &[1000], &|| 100, |a| {
                assert!(a.allowed(&caller(), 0));
                assert!(a.owns(&caller(), 42, 100));
                assert!(!a.owns(&caller(), 42, 99));
                assert!(!a.owns(&caller(), 42, 1000));
                assert_eq!(a.topology().unwrap().displays[0].token, 100);
                17
            }),
            Some(17)
        );
        c.park(2, 100, 42);
        assert!(lend(&c, &v, &w, &[1000], &|| 100, |_| ()).is_none());
    }
    #[test]
    fn identity_generation_and_exact_ui_deadline_are_not_substitutable() {
        let c = claims();
        let w = wire();
        let mut v = value();
        assert!(lend(&c, &v, &w, &[999], &|| 100, |_| ()).is_none());
        v.generation = 43;
        assert!(lend(&c, &v, &w, &[1000], &|| 100, |_| ()).is_none());
        v = value();
        v.expected_client_uid = 1000;
        assert!(lend(&c, &v, &w, &[1000], &|| 100, |_| ()).is_none());
        v = value();
        lend(&c, &v, &w, &[1000], &|| 100, |a| {
            let mut bad = caller();
            bad.uid += 1;
            assert!(!a.owns(&bad, 42, 100));
            bad = caller();
            bad.signer_sha256[0] ^= 1;
            assert!(!a.allowed(&bad, 0));
            bad = caller();
            bad.shared_uid = true;
            assert!(!a.allowed(&bad, 0));
        })
        .unwrap();
    }
    #[test]
    fn rejects_missing_duplicate_phone_or_task_topology_and_time_rollback() {
        let c = claims();
        let v = value();
        let mut w = wire();
        assert!(lend(&c, &v, &w, &[], &|| 100, |_| ()).is_none());
        w[6] = 0;
        assert!(lend(&c, &v, &w, &[1000], &|| 100, |_| ()).is_none());
        w = wire();
        w[4] = 1;
        assert!(lend(&c, &v, &w, &[1000], &|| 100, |_| ()).is_none());
        let v = value();
        assert!(lend(&c, &v, &wire(), &[1000], &|| 99, |_| ()).is_none());
        let mut dup = wire().to_vec();
        dup[3] = 2;
        dup.extend_from_slice(&wire()[5..]);
        assert!(lend(&c, &value(), &dup, &[1000, 1000], &|| 100, |_| ()).is_none());
    }
    #[test]
    fn replaced_or_detached_claim_never_lends_a_cached_wms_observation() {
        let mut c = claims();
        let v = value();
        let mut next = lease();
        next.expires = 1100;
        assert!(c.renew(next, 101, true));
        assert!(lend(&c, &v, &wire(), &[1000], &|| 100, |_| ()).is_none());
        let mut fresh = value();
        fresh.observed_at = 101;
        assert!(lend(&c, &fresh, &wire(), &[1100], &|| 101, |_| ()).is_some());
        c.detach(2, 100);
        assert!(lend(&c, &fresh, &wire(), &[1100], &|| 101, |_| ()).is_none());
    }
    #[test]
    fn raw_boundary_refuses_missing_callback_and_bad_spans_before_claim_borrow() {
        unsafe extern "C" fn unused(_: *mut c_void, _: *const AuthorityWitness) -> u8 {
            1
        }
        unsafe extern "C" fn clock() -> i64 {
            100
        }
        assert_eq!(
            unsafe {
                external_desktop_input_with_wms_authority(
                    std::ptr::null(),
                    std::ptr::null_mut(),
                    Some(clock),
                    Some(unused),
                )
            },
            0
        );
        let mut v = value();
        assert_eq!(
            unsafe { external_desktop_input_with_wms_authority(&v, std::ptr::null_mut(), Some(clock), None) },
            0
        );
        v.topology_snapshot.len = MAX_TOPOLOGY + 1;
        assert_eq!(
            unsafe {
                external_desktop_input_with_wms_authority(&v, std::ptr::null_mut(), Some(clock), Some(unused))
            },
            0
        );
        v.topology_snapshot.len = 1; // Null readable-storage pointer is refused.
        assert_eq!(
            unsafe {
                external_desktop_input_with_wms_authority(&v, std::ptr::null_mut(), Some(clock), Some(unused))
            },
            0
        );
    }
    #[test]
    fn expiry_during_callback_uses_actual_native_clock_not_old_live_time() {
        use std::cell::Cell;
        let c = claims();
        let v = value();
        let now = Cell::new(100);
        lend(&c, &v, &wire(), &[1000], &|| now.get(), |a| {
            assert!(a.owns(&caller(), 42, 100));
            now.set(1000);
            assert!(!a.owns(&caller(), 42, 100)); // Same stale Live cannot revive it.
            now.set(99);
            assert!(!a.owns(&caller(), 42, 100));
        })
        .unwrap();
    }

    #[test]
    fn future_coverage_is_exact_and_does_not_relax_observation_time() {
        use std::cell::Cell;
        let c = claims();
        let v = value();
        let now = Cell::new(100);
        lend(&c, &v, &wire(), &[1000], &|| now.get(), |a| {
            assert!(!a.owns(&caller(), 42, 999)); // future != observed current time
            assert!(a.covers_until(&caller(), 42, 100, 1000));
            for (generation, at, end) in [
                (43, 100, 1000), (42, 99, 1000), (42, 101, 1000),
                (42, 100, 1001), (42, 100, i64::MAX), (42, 100, 100),
                (42, 100, -1), (42, -1, 1000),
            ] {
                assert!(!a.covers_until(&caller(), generation, at, end));
            }
            let mut foreign = caller();
            foreign.uid += 1;
            assert!(!a.covers_until(&foreign, 42, 100, 1000));
            foreign = caller(); foreign.signer_sha256[0] ^= 1;
            assert!(!a.covers_until(&foreign, 42, 100, 1000));
            foreign = caller(); foreign.shared_uid = true;
            assert!(!a.covers_until(&foreign, 42, 100, 1000));
            now.set(1000);
            assert!(!a.covers_until(&caller(), 42, 100, 1000));
            now.set(99);
            assert!(!a.covers_until(&caller(), 42, 100, 1000));
        }).unwrap();
    }

    #[test]
    fn real_wms_lender_renews_the_real_machine_without_future_clock_ownership() {
        use external_desktop_broker_core::native_authority::{Environment, Lease};
        use external_desktop_broker_core::native_frame::{Frame, Snapshot};
        use external_desktop_broker_core::native_presentations::ViewportOrigin;
        use external_desktop_broker_core::native_stage::{Intent, IntentObservation, Output, Refusal, StageMachine};
        let c = claims();
        let v = value();
        let w = wire();
        let decoded = decode_snapshot(&w).unwrap();
        let snapshot: Snapshot<'_> = decoded.snapshot();
        let frame = Frame { generation: 42, base_revision: snapshot.revision,
            topology_revision: snapshot.topology.revision, focused_display_token: 0,
            focused_token: 0, placements: &[], shell_regions: &[] };
        let origins = [ViewportOrigin { display_token: 100, x: 0, y: 0 }];
        let outputs = [Output { display: snapshot.topology.displays[0], incarnation: 100, rotation: 0 }];
        let original = Intent { atlas_revision: 1,
            lease: Lease { generation: 42, uid: 10152, user_id: 0 }, expires_at: 500,
            caller: caller(), current: &snapshot, desired: &frame, origins: &origins,
            seams: &[], outputs: &outputs };
        let replacement = Intent { expires_at: 1000, ..original };
        let over = Intent { expires_at: 1001, ..replacement };
        let observation = IntentObservation { caller: caller(), environment: Environment {
            active_user_id: 0, user_enabled: true, locked: false, topology: snapshot.topology },
            outputs: &outputs, now: 100 };
        let mut machine = StageMachine::new();
        lend(&c, &v, &w, &[1000], &|| 100, |a| {
            let handle = machine.admit_intent(&original, a, &observation).unwrap();
            assert!(!a.owns(&caller(), 42, 999));
            assert_eq!(machine.renew_intent(handle, &over, a, &observation), Err(Refusal::Invalid));
            assert_eq!(machine.renew_intent(handle, &replacement, a, &observation), Ok(()));
            assert_eq!(machine.intent_handle(), Some(handle));
        }).unwrap();
        let after_old_deadline = IntentObservation { now: 600, ..observation };
        lend(&c, &v, &w, &[1000], &|| 600, |a| {
            assert!(machine.intent_plan(machine.intent_handle().unwrap(), a, &after_old_deadline).is_ok());
        }).unwrap();
    }

    #[test]
    fn coverage_requires_every_monitors_current_exact_lease() {
        let mut c = claims();
        let v = value();
        let mut w = wire().to_vec();
        w[3] = 2;
        w.extend_from_slice(&[200, 3, 0, 0, 1280, 720, 320, 1, 42]);
        let mut second = UiLease { display: 3, incarnation: 200, expires: 800, ..lease() };
        assert!(c.renew(second, 100, true));
        lend(&c, &v, &w, &[1000, 800], &|| 100, |a| {
            assert!(a.covers_until(&caller(), 42, 100, 800));
            assert!(!a.covers_until(&caller(), 42, 100, 801));
            assert!(!a.owns(&caller(), 42, 799));
        }).unwrap();
        // Even a real renewal replaces the exact observation. The old view
        // cannot claim its old or the new bound after that replacement.
        second.expires = 900;
        assert!(c.renew(second, 101, true));
        assert!(lend(&c, &v, &w, &[1000, 800], &|| 101, |_| ()).is_none());
        lend(&c, &v, &w, &[1000, 900], &|| 101, |a| {
            assert!(a.covers_until(&caller(), 42, 101, 900));
            assert!(!a.covers_until(&caller(), 42, 101, 901));
        }).unwrap();
        assert!(c.park(3, 200, 42));
        assert!(lend(&c, &v, &w, &[1000, 900], &|| 101, |_| ()).is_none());
    }
}
