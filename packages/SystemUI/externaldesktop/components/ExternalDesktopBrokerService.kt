package com.android.wm.shell.externaldesktop

import android.app.Service
import android.content.Intent
import android.os.IBinder

/** Exported, but possessing this Binder is not authorization; each call checks UID/signature. */
class ExternalDesktopBrokerService : Service() {
    override fun onBind(intent: Intent): IBinder? =
        if (intent.action == ExternalDesktopController.BIND_ACTION) ExternalDesktopController.instance?.binder else null
}
