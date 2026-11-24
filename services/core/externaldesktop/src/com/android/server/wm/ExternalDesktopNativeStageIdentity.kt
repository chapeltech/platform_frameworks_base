package com.android.server.wm

import com.android.wm.shell.externaldesktop.ControllerApproval

/** Immutable OS observation, not a Binder permission or a lease issuer. */
internal data class NativeStageClient(val uid: Int, val user: Int, val signer: String)

internal object ExternalDesktopNativeStageIdentity {
    internal fun resolve(wm: WindowManagerService, user: Int): NativeStageClient? {
        check(Thread.holdsLock(wm.mGlobalLock))
        if (user < 0 || user != wm.mCurrentUserId) return null
        val approved = ControllerApproval.approved(wm.mContext, user) ?: return null
        return NativeStageClient(approved.uid, user, approved.signer)
    }
}
