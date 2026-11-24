//! Explicit host-only cross-language test fixture, not an exported lease issuer.
//! The build profile links the real C++ object and enables only this test cfg.
use crate::stage_ffi::{with_authority_view, AuthorityWitness};
use external_desktop_broker_core::authority::{Caller, IdentityCheck};
use external_desktop_broker_core::layout::Rect;
use external_desktop_broker_core::native_authority::{Authority, Environment, Lease};
use external_desktop_broker_core::native_frame::{Display, Topology};
use external_desktop_broker_core::native_stage::AuthorityView;

extern "C" {
    fn external_desktop_stage_cpp_caller(authority: *const AuthorityWitness) -> i32;
}

fn displays() -> [Display; 2] {
    [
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
    ]
}

fn lend_to_cpp(view: &dyn AuthorityView) {
    with_authority_view(view, |witness| {
        // SAFETY: the shared lender's exact envelope and borrowed view remain
        // alive for this entire synchronous C++ call. Neither native caller
        // nor facade retains the pointer or interprets it as the opaque ZST.
        assert_eq!(unsafe { external_desktop_stage_cpp_caller(witness) }, 0);
    });
}

#[test]
fn real_cpp_caller_frees_values_and_drives_existing_stage_machine() {
    let package = "android.externaldesktop.authenticated";
    let caller = Caller {
        uid: 10152,
        user_id: 0,
        package_name: package,
        signer_sha256: [0xab; 32],
        shared_uid: false,
    };
    let displays = displays();
    let environment = Environment {
        active_user_id: 0,
        user_enabled: true,
        locked: false,
        topology: Topology {
            revision: 2,
            displays: &displays,
        },
    };
    let mut authority = Authority::new(package, [0xab; 32], 42).unwrap();
    authority.open(&caller, &environment, 3, 100).unwrap();
    lend_to_cpp(&authority);
    assert!(authority.owns(&caller, 42, 100));
}

// Public-value fixture for a future private native lease borrow, NOT the real
// WMS producer. No Authority::new/open, renewal, session map or issuer is used.
struct ReadOnlyLeaseView<'a> {
    pin: &'a IdentityCheck<'static>,
    lease: &'a Lease,
    topology: Topology<'a>,
    observed_at: i64,
    expires: i64,
}

impl AuthorityView for ReadOnlyLeaseView<'_> {
    fn allowed(&self, caller: &Caller<'_>, active_user: i32) -> bool {
        self.pin.allowed(caller, active_user)
    }

    fn owns(&self, caller: &Caller<'_>, generation: i64, now: i64) -> bool {
        self.lease.generation == generation
            && self.lease.uid == caller.uid
            && self.pin.allowed(caller, self.lease.user_id)
            && now >= self.observed_at
            && now < self.expires
    }

    fn covers_until(&self, caller: &Caller<'_>, generation: i64, now: i64, expires_at: i64) -> bool {
        expires_at > now && expires_at <= self.expires && self.owns(caller, generation, now)
    }

    fn topology(&self) -> Option<Topology<'_>> {
        Some(self.topology)
    }
}

#[test]
fn same_cpp_caller_borrows_an_independent_read_only_lease_view() {
    let pin = IdentityCheck::new("android.externaldesktop.authenticated", [0xab; 32]).unwrap();
    let lease = Lease {
        generation: 42,
        uid: 10152,
        user_id: 0,
    };
    let displays = displays();
    let view = ReadOnlyLeaseView {
        pin: &pin,
        lease: &lease,
        topology: Topology {
            revision: 2,
            displays: &displays,
        },
        observed_at: 100,
        expires: 5100,
    };
    lend_to_cpp(&view);
    assert_eq!(lease.generation, 42);
}
