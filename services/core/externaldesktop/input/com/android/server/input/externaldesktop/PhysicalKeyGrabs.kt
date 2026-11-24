package com.android.server.input.externaldesktop

/** Pure mechanism shared by system_server and host tests. All calls are made
 * under the input bridge's lock. Owner is an exact lease identity, not a UID.
 * Retired captures leave bounded drain tombstones so a later UP cannot leak
 * into a different app or the phone after its DOWN was consumed externally. */
internal class PhysicalKeyGrabs<T : Any> {
    data class Grab(val scanCode: Int, val modifiers: Int, val anyModifier: Boolean)
    data class Event(val display: Int, val action: Int, val scanCode: Int, val keyCode: Int,
        val modifiers: Int, val repeat: Int, val device: Int, val downTime: Long,
        val eventTime: Long, val canceled: Boolean = false)
    data class Delivery<T>(val owner: T, val event: Event)
    data class Result<T>(val consumed: Boolean, val deliveries: List<Delivery<T>>)
    private data class PairKey(val device: Int, val scan: Int, val down: Long)
    private data class Registration<T>(val owner: T, val grabs: List<Grab>)
    private data class Capture<T>(val owner: T, val event: Event)
    private val registrations = mutableMapOf<Int, Registration<T>>()
    private val captured = linkedMapOf<PairKey, Capture<T>>()
    private val drains = linkedSetOf<PairKey>()

    companion object {
        const val MAX_GRABS = 256
        const val MODIFIERS = 0x0071100f
        fun valid(grabs: List<Grab>): Boolean = grabs.size <= MAX_GRABS &&
            grabs.distinct().size == grabs.size && grabs.all {
                it.scanCode in 0..65535 && it.modifiers and MODIFIERS.inv() == 0 &&
                    (!it.anyModifier || it.modifiers == 0)
            }
    }

    fun replace(display: Int, owner: T, grabs: List<Grab>, now: Long): List<Delivery<T>> {
        require(display > 0 && valid(grabs))
        val old = registrations[display]
        val released = if (old != null && (old.owner !== owner || old.grabs != grabs))
            retire(old.owner, now) else emptyList()
        if (grabs.isEmpty()) registrations.remove(display)
        else registrations[display] = Registration(owner, grabs.toList())
        return released
    }

    fun retire(owner: T, now: Long): List<Delivery<T>> {
        registrations.entries.removeAll { it.value.owner === owner }
        return cancelExcept(now) { it !== owner }
    }

    private fun cancelExcept(now: Long, keep: (T) -> Boolean): List<Delivery<T>> {
        val result = mutableListOf<Delivery<T>>()
        val iterator = captured.iterator()
        while (iterator.hasNext()) {
            val (key, capture) = iterator.next()
            if (keep(capture.owner)) continue
            iterator.remove()
            drains.add(key)
            result.add(Delivery(capture.owner, capture.event.copy(action = 1, repeat = 0,
                eventTime = now.coerceAtLeast(capture.event.eventTime), canceled = true)))
        }
        return result
    }

    fun route(event: Event, eligible: T?): Result<T> {
        val releases = cancelExcept(event.eventTime) { it === eligible }
        if (event.action !in 0..1) return Result(false, releases)
        val key = PairKey(event.device, event.scanCode, event.downTime)
        if (key in drains) {
            if (event.action == 1) drains.remove(key)
            return Result(true, releases)
        }
        val capture = captured[key]
        if (capture != null) {
            if (event.action == 1) captured.remove(key)
            return Result(true, releases + Delivery(capture.owner,
                event.copy(display = capture.event.display)))
        }
        val registration = registrations[event.display]
        if (eligible == null || registration?.owner !== eligible || event.action != 0 ||
            event.repeat != 0 || event.canceled || event.scanCode <= 0 || captured.size + drains.size >= MAX_GRABS ||
            !registration.grabs.any { (it.scanCode == 0 || it.scanCode == event.scanCode) &&
                (it.anyModifier || it.modifiers == event.modifiers) }) return Result(false, releases)
        captured[key] = Capture(eligible, event)
        return Result(true, releases + Delivery(eligible, event))
    }
}
