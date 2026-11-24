package com.android.server.input.externaldesktop

import org.junit.Assert.*
import org.junit.Test

class PhysicalKeyGrabsTest {
    private val owner = Any()
    private val router = PhysicalKeyGrabs<Any>()
    private val meta = 0x10000
    private fun event(display: Int = 2, action: Int = 0, repeat: Int = 0,
        modifiers: Int = meta, down: Long = 10, device: Int = 7, scan: Int = 28) =
        PhysicalKeyGrabs.Event(display, action, scan, 66, modifiers, repeat, device,
            down, 20L + repeat)
    private fun register(any: Boolean = false) = router.replace(2, owner,
        listOf(PhysicalKeyGrabs.Grab(28, if (any) 0 else meta, any)), 1)

    @Test fun matchedDownRepeatAndUpAreExactBalancedPair() {
        register()
        val down = router.route(event(), owner)
        assertTrue(down.consumed); assertEquals(0, down.deliveries.single().event.action)
        assertEquals(3, router.route(event(repeat = 3), owner).deliveries.single().event.repeat)
        // A modifier may already be released when the grabbed key goes up.
        val up = router.route(event(action = 1, modifiers = 0), owner)
        assertTrue(up.consumed); assertEquals(1, up.deliveries.single().event.action)
        assertFalse(router.route(event(action = 1), owner).consumed)
    }
    @Test fun unmatchedModifierAndDifferentPhysicalKeyPassThrough() {
        register()
        assertFalse(router.route(event(modifiers = 0), owner).consumed)
        assertFalse(router.route(event(scan = 29), owner).consumed)
    }
    @Test fun phoneAndUnfocusedDisplayNeverStartCapture() {
        register()
        assertFalse(router.route(event(display = 0), owner).consumed)
        assertFalse(router.route(event(), null).consumed)
    }
    @Test fun staleOwnerCannotUseReplacementLease() {
        register()
        val replacement = Any()
        router.replace(2, replacement, listOf(PhysicalKeyGrabs.Grab(28, meta, false)), 30)
        assertFalse(router.route(event(), owner).consumed)
        assertTrue(router.route(event(), replacement).consumed)
    }
    @Test fun focusLossSendsCanceledReleaseAndDrainsUpOnPhone() {
        register(); router.route(event(), owner)
        val lost = router.route(event(display = 0, scan = 42, down = 15), null)
        assertFalse(lost.consumed)
        val release = lost.deliveries.single()
        assertSame(owner, release.owner); assertEquals(2, release.event.display)
        assertEquals(1, release.event.action); assertTrue(release.event.canceled)
        val up = router.route(event(display = 0, action = 1), null)
        assertTrue(up.consumed); assertTrue(up.deliveries.isEmpty())
    }
    @Test fun retirementBalancesBeforeReplacementAndCannotRetireNewOwner() {
        register(); router.route(event(), owner)
        val replacement = Any()
        val canceled = router.replace(2, replacement,
            listOf(PhysicalKeyGrabs.Grab(28, meta, false)), 40)
        assertTrue(canceled.single().event.canceled)
        assertTrue(router.retire(owner, 50).isEmpty())
        assertTrue(router.route(event(action = 1), replacement).consumed)
        assertTrue(router.route(event(down = 60), replacement).consumed)
    }
    @Test fun anyModifierUsesExactScanCodeButAcceptsLockState() {
        register(any = true)
        assertTrue(router.route(event(modifiers = 0x200001), owner).consumed)
    }
    @Test fun orphanRepeatAndMismatchedDeviceCannotCreateOrReleaseCapture() {
        register()
        assertFalse(router.route(event(repeat = 1), owner).consumed)
        router.route(event(), owner)
        assertFalse(router.route(event(action = 1, device = 8), owner).consumed)
        assertTrue(router.route(event(action = 1), owner).consumed)
    }
    @Test fun invalidAndUnboundedGrabDeclarationsAreRejected() {
        assertFalse(PhysicalKeyGrabs.valid(listOf(PhysicalKeyGrabs.Grab(-1, meta, false))))
        assertFalse(PhysicalKeyGrabs.valid(listOf(PhysicalKeyGrabs.Grab(28, 0x20000, false))))
        assertFalse(PhysicalKeyGrabs.valid(listOf(PhysicalKeyGrabs.Grab(28, meta, true))))
        assertFalse(PhysicalKeyGrabs.valid(List(257) { PhysicalKeyGrabs.Grab(it + 1, 0, false) }))
        assertFalse(PhysicalKeyGrabs.valid(List(2) { PhysicalKeyGrabs.Grab(28, 0, false) }))
    }
    @Test fun emptyReplacementReleasesAndDisablesWithoutLeakingUp() {
        register(); router.route(event(), owner)
        assertTrue(router.replace(2, owner, emptyList(), 30).single().event.canceled)
        assertTrue(router.route(event(action = 1), owner).consumed)
        assertFalse(router.route(event(down = 40), owner).consumed)
    }
    @Test fun anyKeyMatchesPhysicalScansButNeverVirtualScanZero() {
        router.replace(2, owner, listOf(PhysicalKeyGrabs.Grab(0, meta, false)), 1)
        assertFalse(router.route(event(scan = 0), owner).consumed)
        assertTrue(router.route(event(scan = 99), owner).consumed)
    }
}
