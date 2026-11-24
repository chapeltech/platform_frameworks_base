package com.android.server.input;

import java.lang.ref.WeakReference;

/** PRIVATE bounded scheduling only. No authority, native handle, SC or frame is owned here. */
final class ExternalDesktopStageBatchWakeups {
    interface Poster { boolean post(Runnable action); }
    private final Poster mPoster;
    private WeakReference<InputManagerInternal.ExternalDesktopStageTicket> mTicket =
            new WeakReference<>(null);
    private WeakReference<InputManagerInternal.ExternalDesktopStageBatchListener> mListener =
            new WeakReference<>(null);
    private long mOffered;
    private long mPending;
    private boolean mPosted;

    ExternalDesktopStageBatchWakeups(Poster poster) { mPoster = poster; }

    synchronized boolean register(InputManagerInternal.ExternalDesktopStageTicket ticket,
            InputManagerInternal.ExternalDesktopStageBatchListener listener) {
        if (ticket == null || listener == null) return false;
        if (mTicket.get() == ticket) return mListener.get() == listener;
        mTicket = new WeakReference<>(ticket);
        mListener = new WeakReference<>(listener);
        mOffered = 0;
        mPending = 0;
        // Reuse an already queued generic drain; do not accumulate one per replacement.
        return true;
    }

    synchronized void clear(InputManagerInternal.ExternalDesktopStageTicket ticket) {
        if (mTicket.get() != ticket) return; // Late teardown cannot clear its successor.
        mTicket.clear();
        mListener.clear();
        mPending = 0;
        mOffered = 0;
        // A queued drain owns only this weak slot, not the removed registration.
    }

    synchronized boolean offer(long incarnation, long epoch, long generation, long batch) {
        final InputManagerInternal.ExternalDesktopStageTicket ticket = mTicket.get();
        if (ticket == null || mListener.get() == null || batch <= 0 || batch <= mOffered ||
                ticket.incarnation != incarnation || ticket.epoch != epoch ||
                ticket.generation != generation) return false;
        mOffered = batch;
        mPending = batch; // Keep only the newest actual complete-batch selector.
        if (mPosted) return true;
        mPosted = true;
        if (!mPoster.post(this::drain)) {
            mPosted = false;
            mPending = 0;
            return false; // No timer or self-retry; a new real batch is required.
        }
        return true;
    }

    private void drain() {
        final InputManagerInternal.ExternalDesktopStageBatchListener listener;
        final long batch;
        synchronized (this) {
            mPosted = false;
            batch = mPending;
            mPending = 0;
            listener = mTicket.get() == null ? null : mListener.get();
        }
        // A replacement/clear after this point is denied again by WMS's weak
        // frame + exact ticket + producer/roster checks at execution time.
        if (listener != null && batch > 0) listener.onWindowInfosBatch(batch);
    }
}
