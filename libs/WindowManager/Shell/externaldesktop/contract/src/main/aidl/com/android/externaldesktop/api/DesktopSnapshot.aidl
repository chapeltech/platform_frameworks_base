package com.android.externaldesktop.api;
import com.android.externaldesktop.api.DesktopTask;
import com.android.externaldesktop.api.DesktopDisplay;

/** Fresh bounded observations; contains no desktop policy authority. */
parcelable DesktopSnapshot {
    long generation;
    long revision;
    long topologyRevision;
    long capabilities;
    DesktopDisplay[] displays;
    DesktopTask[] tasks;
    long focusedDisplayToken;
    long focusedToken;
    // Survives APK/SystemUI restart and changes with system_server.
    long identityEpoch;
    // Trusted phone selection/confirmation is in progress; mutations wait.
    boolean interactionBlocked;
}
