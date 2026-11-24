package com.android.wm.shell.externaldesktop

import android.content.Context
import android.content.pm.PackageManager
import android.content.pm.PermissionInfo
import java.util.Locale

/** Read the OS permission definition, not the caller's resources, a property,
 * or a credential supplied on Binder. No product pin means no controller. */
object ControllerSigner {
    // A build-time framework resource, shared by system_server and WM Shell.
    val controllerPackage: String by lazy {
        android.content.res.Resources.getSystem()
            .getString(com.android.internal.R.string.config_externalDesktopControllerPackage)
    }

    fun configured(context: Context): String? {
        val permission = try {
            context.packageManager.getPermissionInfo("com.android.externaldesktop.permission.OPEN_SETTINGS", 0)
        } catch (_: PackageManager.NameNotFoundException) {
            return null
        }
        if (permission.packageName != "com.android.systemui" ||
            permission.protection != PermissionInfo.PROTECTION_SIGNATURE ||
            permission.protectionFlags != PermissionInfo.PROTECTION_FLAG_KNOWN_SIGNER) return null
        val pin = permission.knownCerts.singleOrNull() ?: return null
        return pin.takeIf { it.length == 64 && it.all { c -> c in '0'..'9' || c in 'A'..'F' || c in 'a'..'f' } }
            ?.lowercase(Locale.ROOT)
    }
}
