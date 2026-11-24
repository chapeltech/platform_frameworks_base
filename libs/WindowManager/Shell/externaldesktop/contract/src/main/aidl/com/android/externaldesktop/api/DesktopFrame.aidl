package com.android.externaldesktop.api;
import com.android.externaldesktop.api.DesktopPlacement;
import com.android.externaldesktop.api.DesktopShellRegion;

/** Complete placement request. Workspace assignment, floating policy, borders
 * and panels belong solely to the APK. */
parcelable DesktopFrame {
    long topologyRevision;
    // Both zero retain focus; nonzero display/zero task focuses empty desktop.
    long focusedDisplayToken;
    long focusedToken;
    DesktopPlacement[] placements;
    DesktopShellRegion[] shellRegions;
}
