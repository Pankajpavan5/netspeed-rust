package com.pankajpavan5.netspeed;

/** JNI bridge to the Rust core (libnetspeed.so). */
public final class Native {
    static {
        System.loadLibrary("netspeed");
    }

    private Native() {
    }

    /**
     * Feeds one counter sample and returns the formatted indicator line.
     *
     * @param rxBytes cumulative received bytes (TrafficStats total)
     * @param txBytes cumulative transmitted bytes (TrafficStats total)
     * @param nowMs monotonic clock in ms (SystemClock.elapsedRealtime)
     * @param bits true for bits/sec display, false for bytes/sec
     */
    public static native String line(long rxBytes, long txBytes, long nowMs, boolean bits);
}
