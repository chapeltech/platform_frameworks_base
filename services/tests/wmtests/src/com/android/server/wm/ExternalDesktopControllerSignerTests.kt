package com.android.server.wm

import android.content.pm.ApplicationInfo
import android.content.pm.PackageInfo
import android.content.pm.PackageManager
import android.content.pm.Signature
import android.content.pm.SigningInfo
import androidx.test.filters.SmallTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Test
import org.mockito.Mockito.mock
import org.mockito.Mockito.`when`
import com.android.wm.shell.externaldesktop.ControllerApproval

@SmallTest
class ExternalDesktopControllerSignerTests {
    private val name = "com.example.controller"
    private val uid = 10123
    private val pm = mock(PackageManager::class.java)
    private val signing = mock(SigningInfo::class.java)
    private val info = PackageInfo().apply {
        applicationInfo = ApplicationInfo().apply { uid = this@ExternalDesktopControllerSignerTests.uid }
        firstInstallTime = 100L
        signingInfo = signing
    }

    init {
        `when`(pm.getPackageInfo(name, PackageManager.GET_SIGNING_CERTIFICATES)).thenReturn(info)
        `when`(pm.getPackagesForUid(uid)).thenReturn(arrayOf(name))
        `when`(signing.apkContentsSigners).thenReturn(arrayOf(Signature(byteArrayOf(1))))
    }

    @Test fun normalUpdateKeepsTheInstallationIdentity() {
        val current = checkNotNull(ControllerApproval.inspect(pm, name, 0))
        assertEquals(current, ControllerApproval.parse(current.encode()))
        info.lastUpdateTime = 600L
        info.setLongVersionCode(100L)
        assertEquals(current, ControllerApproval.inspect(pm, name, 0))
    }

    @Test fun differentSignerOrNewInstallationNeverMatches() {
        val approved = checkNotNull(ControllerApproval.inspect(pm, name, 0))
        `when`(signing.apkContentsSigners).thenReturn(arrayOf(Signature(byteArrayOf(2))))
        assertNotEquals(approved, ControllerApproval.inspect(pm, name, 0))
        `when`(signing.apkContentsSigners).thenReturn(arrayOf(Signature(byteArrayOf(1))))
        info.firstInstallTime++
        assertNotEquals(approved, ControllerApproval.inspect(pm, name, 0))
        `when`(pm.getPackageInfo(name, PackageManager.GET_SIGNING_CERTIFICATES))
            .thenThrow(PackageManager.NameNotFoundException())
        assertNull(ControllerApproval.inspect(pm, name, 0))
    }

    @Test fun nonSoleAndCrossUserOwnersAreNotEligible() {
        assertNull(ControllerApproval.inspect(pm, name, 1))
        `when`(pm.getPackagesForUid(uid)).thenReturn(arrayOf(name, "com.example.other"))
        assertNull(ControllerApproval.inspect(pm, name, 0))
        assertNull(ControllerApproval.parse(null))
        assertNull(ControllerApproval.parse(name + " 1000 100 " + "a".repeat(64)))
    }
}
