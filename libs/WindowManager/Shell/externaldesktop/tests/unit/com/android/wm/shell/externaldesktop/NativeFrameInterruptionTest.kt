package com.android.wm.shell.externaldesktop

import org.junit.Assert.*
import org.junit.Test
import com.android.externaldesktop.api.*

class NativeFrameInterruptionTest {
    private fun snapshot(focus: Long = 1, tokens: List<Long> = listOf(1,2)) = DesktopSnapshot().apply {
        generation = 71; identityEpoch = 31; revision = 8; topologyRevision = 6
        focusedDisplayToken = 9; focusedToken = focus
        tasks = tokens.map { token -> DesktopTask().apply {
            this.token = token; displayToken = 9; visible = true; inputEnabled = true
        } }.toTypedArray()
    }
    private fun frame(display: Long = 0, task: Long = 0) = longArrayOf(71,8,6,display,task,2,0)
    private fun interrupted(before: DesktopSnapshot, after: DesktopSnapshot, frame: LongArray = frame(),
        now: Long = 100) = NativeFrameInterruption.superseded(before,after,frame,now,15000)

    @Test fun competingLiveAppFocusSupersedesRetainFocusFrame() {
        assertTrue(interrupted(snapshot(1),snapshot(2)))
        assertTrue(interrupted(snapshot(0).apply { focusedDisplayToken = 0 },snapshot(2)))
        assertFalse(interrupted(snapshot(1),snapshot(1)))
    }
    @Test fun ownRequestedFocusAndTransientNullDoNotInterrupt() {
        assertFalse(interrupted(snapshot(1),snapshot(2),frame(9,2)))
        assertFalse(interrupted(snapshot(1),snapshot(0)))
        assertFalse(interrupted(snapshot(1),snapshot(3))) // Not an observed app.
        assertFalse(interrupted(snapshot(1),snapshot(2).apply { tasks[1].visible = false }))
        assertFalse(interrupted(snapshot(1),snapshot(2).apply { tasks[1].inputEnabled = false }))
    }
    @Test fun taskCreationOrRemovalInterruptsButObservationOrderDoesNot() {
        assertTrue(interrupted(snapshot(),snapshot(tokens=listOf(1,2,3))))
        assertTrue(interrupted(snapshot(),snapshot(tokens=listOf(1))))
        assertFalse(interrupted(snapshot(),snapshot(tokens=listOf(2,1))))
    }
    @Test fun cannotRelaxDeadlineOrIdentityAndTopologyChecks() {
        for (now in listOf(-1L,15000,15001,Long.MAX_VALUE))
            assertFalse(interrupted(snapshot(),snapshot(2),now=now))
        assertFalse(interrupted(snapshot(),snapshot(2).apply { generation++ }))
        assertFalse(interrupted(snapshot(),snapshot(2).apply { identityEpoch++ }))
        assertFalse(interrupted(snapshot(),snapshot(2).apply { topologyRevision++ }))
        assertFalse(interrupted(snapshot(),snapshot(2),longArrayOf(71)))
        assertFalse(interrupted(snapshot(),snapshot(2),frame().apply { this[0]++ }))
        assertFalse(interrupted(snapshot(),snapshot(2),frame().apply { this[1]++ }))
        assertFalse(interrupted(snapshot(),snapshot(2),frame().apply { this[2]++ }))
    }
}
