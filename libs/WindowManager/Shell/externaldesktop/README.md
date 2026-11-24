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

## Product opt-in

The framework's `config_externalDesktopControllerPackage` and SystemUI's
`config_externalDesktopControllerCerts` are both empty by default.
Select the ordinary APK in a static overlay of
`frameworks/base/core/res/res/values/config_external_desktop.xml`:

```xml
<resources>
    <string name="config_externalDesktopControllerPackage" translatable="false">com.example.controller</string>
</resources>
```

Its manifest supplies the contract components relative to its package
(`.DesktopService`, `.ExternalShellActivity`, `.ExternalHomeActivity`,
`.LauncherActivity`, and `.DesktopPromptActivity`); its internal code
and window-management policy are its own.
For a product which supports the independently signed controller, supply a
**build-time** product resource overlay at
`<overlay>/frameworks/base/packages/SystemUI/res/values/config_external_desktop.xml`:

```xml
<resources>
    <string-array name="config_externalDesktopControllerCerts" translatable="false">
        <item>REPLACE_WITH_64_HEX_DIGITS_OF_CERTIFICATE_SHA256</item>
    </string-array>
</resources>
```

Include that overlay directory in `PRODUCT_PACKAGE_OVERLAYS` and
`PRODUCT_ENFORCE_RRO_EXCLUDED_OVERLAYS`. No key or trusted digest is
checked in here. The pin is read from PackageManager's parsed **SystemUI
permission definition**; empty, invalid, or multiple pins authorize nobody.
The selected controller package/ordinary UID, active user, separate user consent
and display eligibility checks still apply; a matching signature alone is
not a desktop lease. The component and Binder names are private 0.1
integration choices, not a public Android API or an arbitrary provider role.

Build with the product's ordinary Android build. Focused targets include
`m ExternalDesktopSdk services.core.unboosted WindowManager-Shell SystemUI` and
`atest ExternalDesktopKeyGrabTests WmTests:ExternalDesktopControllerSignerTests`.
These are not substitutes for testing
hotplug, lock, controller death and protected phone UI on a running system.
The goldfish product opts into the emulator shortcut profile; physical
products use the ordinary Super prefix. The native-stage product option is
independent of the controller signer and shortcut profile.
