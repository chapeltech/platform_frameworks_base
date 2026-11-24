package com.android.server.input.externaldesktop

import java.util.function.BooleanSupplier
import java.util.function.Consumer

/** Private I/O scheduling only: no lease, frame, native handle or resource is retained.
 * Poster must enqueue asynchronously on the existing InputManager I/O looper.
 * Collector true means another bounded query page, NEVER accepted retirement.
 */
class NativeRetirementWork(
    private val poster: Poster,
    private val collector: BooleanSupplier,
    private val failure: Consumer<Throwable>,
) {
    fun interface Poster { fun post(action: Runnable): Boolean }
    private val lock = Any()
    private var posted = false
    private var dirty = false
    private var disabled = false

    fun signal(): Boolean = synchronized(lock) {
        if (disabled) return@synchronized false
        dirty = true
        postLocked()
    }

    private fun postLocked(): Boolean {
        if (posted) return true
        posted = true
        try {
            if (poster.post(Runnable { drain() })) return true
        } catch (error: Throwable) {
            posted = false
            dirty = false
            throw error
        }
        posted = false
        dirty = false // rejected posts require a new real signal, not a retry loop
        return false
    }

    private fun drain() {
        synchronized(lock) { dirty = false }
        var more = false
        try {
            more = collector.asBoolean
        } catch (error: Throwable) {
            if (error !is Exception && error !is LinkageError) {
                synchronized(lock) { disabled = true }
                throw error
            }
            if (error is LinkageError) synchronized(lock) { disabled = true }
            failure.accept(error)
        } finally {
            synchronized(lock) {
                posted = false
                // Signals racing the collection are retained. Each page is
                // re-enqueued, yielding the I/O thread between bounded jobs.
                if (!disabled && (more || dirty)) postLocked()
            }
        }
    }
}
