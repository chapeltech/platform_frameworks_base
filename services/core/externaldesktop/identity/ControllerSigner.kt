package com.android.wm.shell.externaldesktop

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.UserHandle
import android.provider.Settings
import java.security.MessageDigest

/** A per-installation choice made by the system-owned consent screen. Nothing is
 * authorized by default. PackageManager, not a Binder argument, supplies identity. */
object ControllerApproval {
    const val SETTING = "external_desktop_controller_approval"
    const val SUPERVISE = "com.android.externaldesktop.action.SUPERVISE"
    const val SERVICE_PERMISSION = "android.permission.STATUS_BAR_SERVICE"
    private val nameSyntax = Regex("[a-zA-Z][a-zA-Z0-9_]*(?:\\.[a-zA-Z][a-zA-Z0-9_]*)+")
    private val signerSyntax = Regex("[0-9a-f]{64}")

    data class Installation(val packageName: String, val uid: Int, val firstInstallTime: Long,
        val signer: String) {
        fun encode(): String = "$packageName $uid $firstInstallTime $signer"
        fun component(suffix: String): ComponentName = ComponentName(packageName, packageName + suffix)
        fun digest(): ByteArray = signer.chunked(2).map { it.toInt(16).toByte() }.toByteArray()
    }

    fun parse(value: String?): Installation? {
        if (value == null || value.length > 365) return null
        val fields = value.split(' ')
        if (fields.size != 4 || !nameSyntax.matches(fields[0]) || !signerSyntax.matches(fields[3]))
            return null
        val uid = fields[1].toIntOrNull() ?: return null
        val first = fields[2].toLongOrNull() ?: return null
        if (uid < 0 || UserHandle.getAppId(uid) !in 10000..19999 || first <= 0) return null
        return Installation(fields[0], uid, first, fields[3])
    }

    fun inspect(pm: PackageManager, name: String, user: Int): Installation? {
        if (!nameSyntax.matches(name)) return null
        return try {
            val info = pm.getPackageInfo(name, PackageManager.GET_SIGNING_CERTIFICATES)
            val app = info.applicationInfo ?: return null
            val current = info.signingInfo?.apkContentsSigners?.singleOrNull() ?: return null
            if (UserHandle.getUserId(app.uid) != user || UserHandle.getAppId(app.uid) !in 10000..19999 ||
                pm.getPackagesForUid(app.uid)?.singleOrNull() != name || info.sharedUserId != null ||
                info.firstInstallTime <= 0) return null
            Installation(name, app.uid, info.firstInstallTime,
                MessageDigest.getInstance("SHA-256").digest(current.toByteArray())
                    .joinToString("") { "%02x".format(it.toInt() and 255) })
        } catch (_: PackageManager.NameNotFoundException) {
            null
        }
    }

    fun approved(context: Context, user: Int): Installation? {
        if (user < 0) return null
        val selected = selected(context, user) ?: return null
        val pm = context.createContextAsUser(UserHandle.of(user), 0).packageManager
        return selected.takeIf { inspect(pm, it.packageName, user) == it }
    }

    /** A settings observation alone can invalidate a live claim, never grant another. */
    fun selected(context: Context, user: Int): Installation? =
        parse(Settings.Secure.getStringForUser(context.contentResolver, SETTING, user))

    fun stillSelected(context: Context, user: Int, approved: Installation): Boolean =
        Settings.Secure.getStringForUser(context.contentResolver, SETTING, user) == approved.encode()

    /** The settings screen lists only explicitly advertised controller services. */
    fun candidates(pm: PackageManager, user: Int): List<Installation> =
        pm.queryIntentServices(Intent(SUPERVISE), 0).mapNotNull { candidate ->
            val service = candidate.serviceInfo ?: return@mapNotNull null
            val id = inspect(pm, service.packageName, user) ?: return@mapNotNull null
            id.takeIf { service.name == it.component(".DesktopService").className &&
                service.enabled && service.exported && service.permission == SERVICE_PERMISSION &&
                service.applicationInfo.uid == it.uid }
        }.distinct().sortedBy { it.packageName }
}
