package com.android.externaldesktop.api;
import com.android.externaldesktop.api.DesktopRect;

/** Touchable rectangle for the OS-resolved fixed external shell Activity. */
parcelable DesktopShellRegion {
    long generation;
    long displayToken;
    DesktopRect bounds;
}
