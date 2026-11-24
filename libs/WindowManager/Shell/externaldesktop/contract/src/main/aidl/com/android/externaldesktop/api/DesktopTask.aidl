package com.android.externaldesktop.api;
import com.android.externaldesktop.api.DesktopRect;

/** token is the sole authority. taskId/ownerUid are current observations for
 * joining an application's own native Activity to its presenter window. */
parcelable DesktopTask {
    long token;
    int taskId;
    int ownerUid;
    long displayToken;
    DesktopRect bounds;
    int minimumWidth;
    int minimumHeight;
    boolean resizable;
    boolean visible;
    boolean inputEnabled;
    int zOrder;
    String title;
    String packageName;
    // Observation only; never a client-selected activity or task authority.
    String activityClassName;
}
