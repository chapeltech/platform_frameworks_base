# External desktop controller

This is a private Android platform interface for managing application Tasks
on external displays. The phone display stays under stock Android control.
No particular window manager, display protocol, or external source-staging
script is a dependency of the platform modules.

| Android owner | Source and responsibility |
| --- | --- |
| WM Shell (this directory) | `contract/src/main/aidl` defines the controller/session/callback protocol. `broker` owns admission, Task snapshots, leases and asynchronous results. |
| `services/core/externaldesktop` | System-server checks, task/surface and input operations; shared signer predicate; Rust decision/JNI modules under `native/`. The active native dispatcher/compositor hooks are in the separate `frameworks/native` project. |
| `packages/SystemUI/externaldesktop` | Android service and consent Activity declared in the SystemUI manifest. Recents integration belongs to Launcher3/Quickstep, not to this SDK. |

## User approval

The OS ships with no controller package or signing certificate configured.
A controller advertises its exported `.DesktopService` via
`com.android.externaldesktop.action.SUPERVISE`, guarded by
`android.permission.STATUS_BAR_SERVICE`. The same manifest supplies the
fixed UI roles under its own package: `.ExternalShellActivity`,
`.ExternalHomeActivity`, `.LauncherActivity`, and `.DesktopPromptActivity`.

Open SystemUI's External desktop chooser on the unlocked phone. A user in
the active profile can approve one installed controller or revoke it. No
launch Intent can select or authorize an app. The approval binds the current
package, UID, first-install time, and current signer obtained from
PackageManager. A normal update preserves it; removal or signing identity
change does not. The broker and native leases still check active user,
eligible display, lock and session state.

Build with the product's ordinary Android build. Focused targets include
`m ExternalDesktopSdk services.core.unboosted WindowManager-Shell SystemUI` and
`atest ExternalDesktopKeyGrabTests WmTests:ExternalDesktopControllerSignerTests`.
These are not substitutes for testing
hotplug, lock, controller death and protected phone UI on a running system.
The goldfish product opts into the emulator shortcut profile; physical
products use the ordinary Super prefix. The native-stage product option is
independent of controller approval and the shortcut profile.
