package com.android.server.wm

import android.content.Context
import android.content.pm.PackageManager
import android.content.pm.PermissionInfo
import androidx.test.filters.SmallTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import org.mockito.Mockito.mock
import org.mockito.Mockito.`when`
import com.android.wm.shell.externaldesktop.ControllerSigner

/** The product can opt in one controller certificate, never an APK-provided pin. */
@SmallTest
class ExternalDesktopControllerSignerTests {
    private val permission = "com.android.externaldesktop.permission.OPEN_SETTINGS"
    private val context = mock(Context::class.java)
    private val pm = mock(PackageManager::class.java)
    private val info = PermissionInfo().apply {
        packageName = "com.android.systemui"
        protectionLevel = PermissionInfo.PROTECTION_SIGNATURE or PermissionInfo.PROTECTION_FLAG_KNOWN_SIGNER
    }

    init {
        `when`(context.packageManager).thenReturn(pm)
        `when`(pm.getPermissionInfo(permission, 0)).thenReturn(info)
    }

    @Test fun acceptsOnlyOneWellFormedSystemUiPin() {
        assertNull(ControllerSigner.configured(context))
        info.knownCerts = setOf("A".repeat(64))
        assertEquals("a".repeat(64), ControllerSigner.configured(context))
        info.knownCerts = setOf("A".repeat(64), "B".repeat(64))
        assertNull(ControllerSigner.configured(context))
        info.knownCerts = setOf("X".repeat(64))
        assertNull(ControllerSigner.configured(context))
    }

    @Test fun rejectsForeignAbsentOrWeakerPermission() {
        info.knownCerts = setOf("A".repeat(64))
        info.packageName = "com.example.controller"
        assertNull(ControllerSigner.configured(context))
        info.packageName = "com.android.systemui"
        info.protectionLevel = PermissionInfo.PROTECTION_SIGNATURE
        assertNull(ControllerSigner.configured(context))
        `when`(pm.getPermissionInfo(permission, 0)).thenThrow(PackageManager.NameNotFoundException())
        assertNull(ControllerSigner.configured(context))
    }
}
