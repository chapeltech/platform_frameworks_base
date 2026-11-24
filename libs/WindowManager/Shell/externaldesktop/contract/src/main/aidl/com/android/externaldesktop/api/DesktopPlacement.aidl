package com.android.externaldesktop.api;
import com.android.externaldesktop.api.DesktopRect;

parcelable DesktopPlacement {
    long token;
    long destinationDisplayToken;
    DesktopRect bounds;
    boolean visible;
    boolean inputEnabled;
    // Complete unique sequence 0..taskCount-1; larger numbers are above.
    int zOrder;
    // Unsigned 32-bit opacity. Visual only; does not change visibility or input.
    long opacity = 4294967295;
}
