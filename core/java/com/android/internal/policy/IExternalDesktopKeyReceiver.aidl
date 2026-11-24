package com.android.internal.policy;

/** SystemUI-only exact external desktop lease callback, not a public listener. */
oneway interface IExternalDesktopKeyReceiver {
    void onKey(int displayId, int action, int scanCode, int keyCode, int modifiers,
            int repeatCount, int deviceId, long downTime, long eventTime, boolean canceled);
}
