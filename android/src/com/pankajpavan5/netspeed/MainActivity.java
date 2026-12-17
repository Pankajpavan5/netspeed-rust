package com.pankajpavan5.netspeed;

import android.app.Activity;
import android.net.TrafficStats;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.view.Gravity;
import android.widget.TextView;

/**
 * Minimal demo activity: shows the live NetSpeed line, refreshed every
 * second. Tap toggles bytes/sec vs bits/sec. All math lives in Rust.
 */
public final class MainActivity extends Activity {
    private final Handler handler = new Handler(Looper.getMainLooper());
    private TextView view;
    private boolean bits;

    private final Runnable tick = new Runnable() {
        @Override
        public void run() {
            long rx = TrafficStats.getTotalRxBytes();
            long tx = TrafficStats.getTotalTxBytes();
            long now = SystemClock.elapsedRealtime();
            view.setText(Native.line(rx, tx, now, bits));
            handler.postDelayed(this, 1000L);
        }
    };

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        view = new TextView(this);
        view.setTextSize(20f);
        view.setGravity(Gravity.CENTER);
        view.setOnClickListener(v -> bits = !bits);
        setContentView(view);
    }

    @Override
    protected void onResume() {
        super.onResume();
        handler.removeCallbacks(tick);
        handler.post(tick);
    }

    @Override
    protected void onPause() {
        handler.removeCallbacks(tick);
        super.onPause();
    }
}
