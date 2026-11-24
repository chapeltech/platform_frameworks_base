package com.android.externaldesktop.api;

/** Physical Android/Linux scan code, not an Android logical keycode or X keycode.
 * scanCode == 0 means AnyKey, excluding non-capturable system safety keys.
 * modifiers contains only normalized aggregate Android modifier/lock bits.
 * anyModifier requires modifiers == 0. Replaces the complete bounded grab set. */
parcelable DesktopKeyGrab {
    int scanCode;
    int modifiers;
    boolean anyModifier;
}
