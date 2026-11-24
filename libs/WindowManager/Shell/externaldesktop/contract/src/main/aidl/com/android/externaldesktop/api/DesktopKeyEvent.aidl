package com.android.externaldesktop.api;

/** Copied physical event for an admitted external-display grab. Times are
 * Android uptime milliseconds. A canceled UP balances a retired capture.
 * There is no injection authority and no general phone-key observation. */
parcelable DesktopKeyEvent {
    int action;
    int scanCode;
    int keyCode;
    int modifiers;
    int repeatCount;
    int deviceId;
    long downTime;
    long eventTime;
    boolean canceled;
}
