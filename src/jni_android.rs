//! JNI entry point used by the Android demo activity (`Native.line`).
//!
//! Android-only: compiled into the `cdylib` for `aarch64-linux-android`.
//! The Java side supplies cumulative counters (Android `TrafficStats`) and a
//! monotonic clock (`SystemClock.elapsedRealtime()`); all speed math and
//! formatting stays in the portable Rust core.

use std::sync::{Mutex, OnceLock};

use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jlong};
use jni::EnvUnowned;

use crate::{IndicatorSettings, SpeedTracker, SpeedUnit, UsageTracker};

struct State {
    speed: SpeedTracker,
    usage: UsageTracker,
    settings: IndicatorSettings,
}

fn state() -> &'static Mutex<State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    STATE.get_or_init(|| {
        Mutex::new(State {
            speed: SpeedTracker::new(),
            usage: UsageTracker::new(),
            settings: IndicatorSettings {
                show_down_up_speed: true,
                ..IndicatorSettings::default()
            },
        })
    })
}

/// `Native.line(rxBytes, txBytes, elapsedRealtimeMs, bits)` from Java.
///
/// Returns the formatted indicator line. Never panics across the FFI
/// boundary: lock poisoning falls back to the inner value, JNI failures
/// resolve through `ThrowRuntimeExAndDefault`.
#[no_mangle]
#[allow(clippy::missing_panics_doc)]
pub extern "system" fn Java_com_pankajpavan5_netspeed_Native_line<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    rx_bytes: jlong,
    tx_bytes: jlong,
    now_ms: jlong,
    bits: jboolean,
) -> JString<'local> {
    let text = {
        let lock = state()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut state = lock;
        let unit = if bits {
            SpeedUnit::BitsPerSecond
        } else {
            SpeedUnit::BytesPerSecond
        };
        if state.speed.unit() != unit {
            state.speed.set_unit(unit);
        }
        state
            .speed
            .update(rx_bytes.max(0) as u64, tx_bytes.max(0) as u64, now_ms);
        state.settings.notification_text(&state.speed, &state.usage)
    };
    env.with_env(|env| -> Result<JString<'local>, jni::errors::Error> { env.new_string(text) })
        .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}
