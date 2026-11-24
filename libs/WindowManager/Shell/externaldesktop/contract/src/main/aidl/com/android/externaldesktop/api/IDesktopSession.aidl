package com.android.externaldesktop.api;
import com.android.externaldesktop.api.DesktopFrame;
import com.android.externaldesktop.api.DesktopLaunchPage;
import com.android.externaldesktop.api.DesktopShortcutProfile;
import com.android.externaldesktop.api.DesktopKeyGrab;
import android.view.PointerIcon;

/** Binder identity and a fresh OS session/environment are checked on every call. */
interface IDesktopSession {
    oneway void applyFrame(long generation, long requestId, long baseRevision,
                          in DesktopFrame frame) = 0;
    oneway void focusTask(long generation, long requestId, long baseRevision, long taskToken) = 1;
    oneway void closeTask(long generation, long requestId, long baseRevision, long taskToken) = 2;
    oneway void enableShortcuts(long generation, boolean enabled) = 3;
    oneway void heartbeat(long generation, long sequence) = 4;
    oneway void release(long generation) = 5;
    oneway void enableExternalUi(long generation) = 6;
    // Start only the authenticated APK's fixed external shell on the exact
    // claimed display. No window, surface or input handle crosses this API.
    oneway void showShell(long generation, long displayToken) = 7;
    @nullable DesktopLaunchPage launcherPage(long generation, long catalogId,
                                             long displayToken, int offset) = 8;
    oneway void showLauncher(long generation, long catalogId) = 9;
    oneway void selectLauncher(long generation, long catalogId, int index) = 10;
    // Trusted phone-side exact-task selection and confirmation.
    oneway void showTransferPicker(long generation, long displayToken) = 11;
    // Capability-gated signed/off-screen task placement. applyFrame remains
    // monitor-contained; shell regions are contained for both operations.
    oneway void applySignedFrame(long generation, long requestId, long baseRevision,
                                in DesktopFrame frame) = 12;
    // Current development controls; no legacy transaction ABI is retained.
    @nullable DesktopShortcutProfile getShortcutProfile(long generation) = 13;
    oneway void enableShortcutKeys(long generation, boolean enabled) = 14;
    // Fixed ordinary APK UI only; no prompt text or desktop policy enters OS.
    oneway void showClientPrompt(long generation, long requestId, long displayToken) = 15;
    // Physical passive keyboard grabs. Empty list releases the complete set.
    oneway void replaceKeyGrabs(long generation, in List<DesktopKeyGrab> grabs) = 17;
    /** Fallback for an unspecified mouse cursor; explicit app cursors win. */
    oneway void setDefaultMouseIcon(long generation, long displayToken,
                                   in @nullable PointerIcon icon) = 18;
}
