package com.android.wm.shell.externaldesktop

import android.app.Activity
import android.app.ActivityManager
import android.app.KeyguardManager
import android.os.Build
import android.os.Bundle
import android.os.Process
import android.os.UserHandle
import android.provider.Settings
import android.view.WindowManager
import android.widget.Button
import android.widget.LinearLayout
import android.widget.TextView

/** Explicit system-owned consent. The real component requires DUMP; the client alias requires
 * an install-time known-signer permission pinned to the same public certificate as the broker.
 * No Intent extra or client RPC can enable the broker.
 */
class ExternalDesktopSettingsActivity : Activity() {
    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        val launchedUid = launchedFromUid
        val trustedLauncher = launchedUid == applicationInfo.uid ||
            launchedUid == Process.SYSTEM_UID ||
            (Build.IS_DEBUGGABLE &&
                (launchedUid == Process.SHELL_UID || launchedUid == Process.ROOT_UID)) ||
            (launchedFromPackage == ExternalDesktopController.PACKAGE &&
                ExternalDesktopController.instance?.isAuthorizedClient(launchedUid) == true)
        if (!trustedLauncher) {
            finishAndRemoveTask()
            return
        }
        window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        window.setHideOverlayWindows(true)
        val content = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; setPadding(32, 48, 32, 32) }
        content.addView(TextView(this).apply {
            text = "External desktop\n\nAllow the configured controller app to arrange eligible windows on one external screen. " +
                "The phone keeps Android's normal interface. Disconnecting, locking, disabling or a failed client revokes control.\n\n" +
                "Allowed package: ${ExternalDesktopController.PACKAGE}\nSigning certificate SHA-256:\n${ControllerSigner.configured(this@ExternalDesktopSettingsActivity) ?: "Not configured"}"
            textSize = 18f
        })
        val toggle = Button(this)
        fun enabled() = Settings.Secure.getIntForUser(contentResolver, ExternalDesktopController.ENABLED_SETTING, 0, UserHandle.myUserId()) == 1
        fun label() { toggle.text = if (enabled()) "Disable external desktop" else "Enable external desktop" }
        label()
        toggle.filterTouchesWhenObscured = true
        toggle.setOnClickListener {
            if (ActivityManager.getCurrentUser() != UserHandle.myUserId() ||
                getSystemService(KeyguardManager::class.java).isKeyguardLocked) return@setOnClickListener
            Settings.Secure.putIntForUser(contentResolver, ExternalDesktopController.ENABLED_SETTING,
                if (enabled()) 0 else 1, UserHandle.myUserId())
            label()
        }
        content.addView(toggle)
        setContentView(content)
    }
}
