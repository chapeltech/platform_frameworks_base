package com.android.wm.shell.externaldesktop

import com.android.externaldesktop.api.DesktopSnapshot

/** A native frame may be superseded by normal Task lifetime/focus events.
 * This is a stale request, not proof of application or a failed client. Only
 * trusted OS observations enter here; no APK may claim an interruption.
 */
internal object NativeFrameInterruption {
    fun superseded(before: DesktopSnapshot, after: DesktopSnapshot, desired: LongArray,
        now: Long, deadline: Long): Boolean {
        // Never turn a late/invalid proof into a successful cancellation or
        // bypass scope changes, which the authority handles independently.
        if (now < 0 || deadline <= now || desired.size < 7 ||
            before.generation != after.generation || before.identityEpoch != after.identityEpoch ||
            before.topologyRevision != after.topologyRevision ||
            desired[0] != before.generation || desired[1] != before.revision ||
            desired[2] != before.topologyRevision) return false
        if (before.tasks.map { it.token }.toSet() != after.tasks.map { it.token }.toSet()) return true
        val changed = before.focusedDisplayToken != after.focusedDisplayToken ||
            before.focusedToken != after.focusedToken
        val observedApp = after.tasks.any { it.token == after.focusedToken &&
            it.displayToken == after.focusedDisplayToken && it.visible && it.inputEnabled }
        val requestedFocus = desired[3] == after.focusedDisplayToken && desired[4] == after.focusedToken
        // A null input-window interval is not a competing focus choice. Our
        // own requested focus is an expected part of applying this frame.
        return changed && observedApp && !requestedFocus
    }
}
