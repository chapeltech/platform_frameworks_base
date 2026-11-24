package com.android.server.wm

import android.content.pm.PackageManager
import android.os.UserHandle
import java.security.MessageDigest
import com.android.wm.shell.externaldesktop.ControllerSigner

/** Immutable OS observation, not a Binder permission or a lease issuer. */
internal data class NativeStageClient(val uid: Int, val user: Int, val signer: String)

/** A stage lender must not mistake SystemUI's owner Binder for the APK identity.
 * Resolve the same sole-package/current-certificate predicate and build pin as
 * the broker. No cached UID, caller-provided signer or second trust pin exists.
 */
internal object ExternalDesktopNativeStageIdentity {
    private val PACKAGE = com.android.wm.shell.externaldesktop.ControllerSigner.controllerPackage

    internal fun resolve(wm: WindowManagerService, user: Int): NativeStageClient? {
        check(Thread.holdsLock(wm.mGlobalLock))
        if (user < 0 || user != wm.mCurrentUserId) return null
        return try {
            val pm = wm.mContext.createContextAsUser(UserHandle.of(user), 0).packageManager
            val info = pm.getPackageInfo(PACKAGE, PackageManager.GET_SIGNING_CERTIFICATES)
            val uid = info.applicationInfo?.uid ?: return null
            if (UserHandle.getUserId(uid) != user || UserHandle.getAppId(uid) !in 10000..19999 ||
                info.sharedUserId != null) return null
            val names = pm.getPackagesForUid(uid)
            if (names == null || names.size != 1 || names.single() != PACKAGE) return null
            val signing = info.signingInfo ?: return null
            val current = signing.apkContentsSigners
            val history = signing.signingCertificateHistory
            if (signing.hasMultipleSigners() || current == null || current.size != 1 ||
                history == null || history.size != 1 || history.single() != current.single()) return null
            val signer = MessageDigest.getInstance("SHA-256").digest(current.single().toByteArray())
                .joinToString("") { "%02x".format(it.toInt() and 255) }
            if (signer != ControllerSigner.configured(wm.mContext)) null else NativeStageClient(uid, user, signer)
        } catch (_: PackageManager.NameNotFoundException) {
            null
        }
    }
}
