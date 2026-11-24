package com.android.externaldesktop.api;
import com.android.externaldesktop.api.IDesktopCallback;
import com.android.externaldesktop.api.IDesktopSession;

/** Development 0.1 contract; no platform service is installed by this SDK. */
interface IDesktopBroker {
    int getApiVersion();
    long getCapabilities();
    // The broker selects eligible external displays for the active user and
    // rejects unauthorized callers and every version other than API_VERSION.
    IDesktopSession openSession(int apiVersion, IDesktopCallback callback);
}
