package com.android.server.input;

import static org.junit.Assert.*;

import java.lang.ref.WeakReference;
import java.lang.reflect.Field;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.List;
import org.junit.Test;

/** Executes the production scheduler. It issues no native lease or frame completion. */
public final class ExternalDesktopStageBatchWakeupsTest {
    private static final class Queue implements ExternalDesktopStageBatchWakeups.Poster {
        final ArrayDeque<Runnable> tasks = new ArrayDeque<>();
        boolean accept = true;
        int posts;
        @Override public boolean post(Runnable task) {
            ++posts;
            if (!accept) return false;
            tasks.add(task);
            return true;
        }
        void run() { tasks.remove().run(); }
    }
    private static InputManagerInternal.ExternalDesktopStageTicket ticket(long incarnation) {
        return new InputManagerInternal.ExternalDesktopStageTicket(new Object(), new Object(),
                incarnation, 19, 42);
    }
    private static boolean offer(ExternalDesktopStageBatchWakeups slot, long incarnation, long batch) {
        return slot.offer(incarnation, 19, 42, batch);
    }

    @Test public void newestActualBatchCoalescesAndDuplicateDoesNotSelfRetry() {
        Queue queue = new Queue(); ExternalDesktopStageBatchWakeups slot = new ExternalDesktopStageBatchWakeups(queue);
        var ticket = ticket(17); List<Long> calls = new ArrayList<>();
        InputManagerInternal.ExternalDesktopStageBatchListener listener = calls::add;
        assertTrue(slot.register(ticket, listener));
        assertTrue(offer(slot, 17, 1)); assertTrue(offer(slot, 17, 3));
        assertFalse(offer(slot, 17, 2)); assertEquals(1, queue.tasks.size());
        queue.run(); assertEquals(List.of(3L), calls);
        assertFalse(offer(slot, 17, 3)); assertTrue(queue.tasks.isEmpty());
        assertTrue(offer(slot, 17, 4)); queue.run();
        assertEquals(List.of(3L, 4L), calls);
    }

    @Test public void foreignOwnerEpochGenerationAndInvalidBatchNeverPost() {
        Queue queue = new Queue(); ExternalDesktopStageBatchWakeups slot = new ExternalDesktopStageBatchWakeups(queue);
        var ticket = ticket(17); InputManagerInternal.ExternalDesktopStageBatchListener listener = b -> fail();
        assertTrue(slot.register(ticket, listener));
        assertFalse(offer(slot, 18, 1)); assertFalse(slot.offer(17, 20, 42, 1));
        assertFalse(slot.offer(17, 19, 43, 1)); assertFalse(offer(slot, 17, 0));
        assertFalse(offer(slot, 17, -1)); assertEquals(0, queue.posts);
    }

    @Test public void replacementReusesOneQueuedDrainAndOnlyNewestRegistration() {
        Queue queue = new Queue(); ExternalDesktopStageBatchWakeups slot = new ExternalDesktopStageBatchWakeups(queue);
        var old = ticket(17); var next = ticket(18);
        List<Long> first = new ArrayList<>(), second = new ArrayList<>();
        InputManagerInternal.ExternalDesktopStageBatchListener a = first::add, b = second::add;
        assertTrue(slot.register(old, a)); assertTrue(offer(slot, 17, 8));
        assertTrue(slot.register(next, b)); assertTrue(offer(slot, 18, 1));
        assertEquals(1, queue.tasks.size()); slot.clear(old); queue.run();
        assertTrue(first.isEmpty()); assertEquals(List.of(1L), second);
    }

    @Test public void teardownPendingIsNotDeliveredAndCannotClearSuccessor() {
        Queue queue = new Queue(); ExternalDesktopStageBatchWakeups slot = new ExternalDesktopStageBatchWakeups(queue);
        var old = ticket(17); var next = ticket(18); List<Long> calls = new ArrayList<>();
        InputManagerInternal.ExternalDesktopStageBatchListener listener = calls::add;
        assertTrue(slot.register(old, listener)); assertTrue(offer(slot, 17, 1));
        slot.clear(old); queue.run(); assertTrue(calls.isEmpty());
        assertFalse(offer(slot, 17, 2)); assertTrue(slot.register(next, listener));
        slot.clear(old); assertTrue(offer(slot, 18, 1)); queue.run();
        assertEquals(List.of(1L), calls);
    }

    @Test public void sameTicketCannotResetSequenceOrReplaceListener() {
        Queue queue = new Queue(); ExternalDesktopStageBatchWakeups slot = new ExternalDesktopStageBatchWakeups(queue);
        var ticket = ticket(17); List<Long> calls = new ArrayList<>();
        InputManagerInternal.ExternalDesktopStageBatchListener listener = calls::add;
        assertTrue(slot.register(ticket, listener)); assertTrue(offer(slot, 17, 9)); queue.run();
        assertTrue(slot.register(ticket, listener));
        assertFalse(slot.register(ticket, b -> fail()));
        assertFalse(offer(slot, 17, 9)); assertEquals(List.of(9L), calls);
    }

    @Test public void failedPostNeedsNewRealBatchNotTimerOrSameBatch() {
        Queue queue = new Queue(); queue.accept = false;
        ExternalDesktopStageBatchWakeups slot = new ExternalDesktopStageBatchWakeups(queue);
        var ticket = ticket(17); List<Long> calls = new ArrayList<>();
        InputManagerInternal.ExternalDesktopStageBatchListener listener = calls::add;
        assertTrue(slot.register(ticket, listener)); assertFalse(offer(slot, 17, 1));
        queue.accept = true; assertFalse(offer(slot, 17, 1));
        assertTrue(queue.tasks.isEmpty()); assertTrue(offer(slot, 17, 2)); queue.run();
        assertEquals(List.of(2L), calls); assertEquals(2, queue.posts);
    }

    @Test public void queuedDrainHoldsOnlyWeakTicketAndListener() throws Exception {
        Queue queue = new Queue(); ExternalDesktopStageBatchWakeups slot = new ExternalDesktopStageBatchWakeups(queue);
        var ticket = ticket(17); InputManagerInternal.ExternalDesktopStageBatchListener listener = b -> fail();
        assertTrue(slot.register(ticket, listener)); assertTrue(offer(slot, 17, 1));
        // Deterministically clear the actual WeakReferences, not a GC/timing assertion.
        for (String name : List.of("mTicket", "mListener")) {
            Field field = ExternalDesktopStageBatchWakeups.class.getDeclaredField(name);
            assertEquals(WeakReference.class, field.getType()); field.setAccessible(true);
            ((WeakReference<?>) field.get(slot)).clear();
        }
        queue.run(); assertTrue(queue.tasks.isEmpty()); assertFalse(offer(slot, 17, 2));
    }

    @Test public void listenerRunsOutsideMonitorAndReentrantOfferIsBounded() {
        Queue queue = new Queue(); ExternalDesktopStageBatchWakeups slot = new ExternalDesktopStageBatchWakeups(queue);
        var ticket = ticket(17); List<Long> calls = new ArrayList<>();
        InputManagerInternal.ExternalDesktopStageBatchListener listener = batch -> {
            assertFalse(Thread.holdsLock(slot)); calls.add(batch);
            if (batch == 1) { assertTrue(offer(slot, 17, 2)); assertTrue(offer(slot, 17, 3)); }
        };
        assertTrue(slot.register(ticket, listener)); assertTrue(offer(slot, 17, 1));
        queue.run(); assertEquals(1, queue.tasks.size()); queue.run();
        assertEquals(List.of(1L, 3L), calls); assertTrue(queue.tasks.isEmpty());
    }
}
