package com.android.wm.shell.externaldesktop

import android.app.Activity
import android.app.ActivityManager
import android.app.KeyguardManager
import android.os.Bundle
import android.os.UserHandle
import android.provider.Settings
import android.view.Display
import android.view.WindowManager
import android.widget.Button
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView

/** Only a deliberate tap on the unlocked phone can approve an installation.
 * The launching Intent never supplies a candidate, nor can a controller self-grant. */
class ExternalDesktopSettingsActivity : Activity() {
    private fun eligible() = display?.displayId == Display.DEFAULT_DISPLAY &&
        ActivityManager.getCurrentUser() == UserHandle.myUserId() &&
        !getSystemService(KeyguardManager::class.java).isKeyguardLocked

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        window.setHideOverlayWindows(true)
    }

    override fun onResume() {
        super.onResume()
        if (!eligible()) finish() else showChoices()
    }

    private fun showChoices() {
        val user = UserHandle.myUserId()
        val choices = ControllerApproval.candidates(packageManager, user)
        val approved = ControllerApproval.approved(this, user)
        val content = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(32, 48, 32, 32)
        }
        content.addView(TextView(this).apply {
            text = "External desktop\n\nOnly approve an app you trust to see and arrange windows on external displays. " +
                "The phone display stays under Android control.\n\n" +
                (approved?.let { "Approved app: " + it.packageName } ?: "No app approved.")
            textSize = 18f
        })
        fun button(label: String, action: () -> Unit) {
            content.addView(Button(this).apply {
                text = label
                filterTouchesWhenObscured = true
                setOnClickListener {
                    if (!eligible() || !hasWindowFocus()) return@setOnClickListener
                    action()
                    showChoices()
                }
            })
        }
        button("Revoke external desktop access") {
            Settings.Secure.putStringForUser(contentResolver, ControllerApproval.SETTING, null, user)
        }
        // Require revocation first, rather than silently switching a live lease.
        if (approved == null) choices.forEach { installation ->
            button("Approve " + installation.packageName) {
                if (installation in ControllerApproval.candidates(packageManager, user)) {
                    Settings.Secure.putStringForUser(contentResolver, ControllerApproval.SETTING,
                        installation.encode(), user)
                }
            }
        }
        setContentView(ScrollView(this).apply { addView(content) })
    }
}
