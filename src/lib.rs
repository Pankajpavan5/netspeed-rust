//! Network speed and daily-data-usage computation.
//!
//! Rust port of the portable core of `NetSpeed` Indicator `1.10.0`
//! (`com.nisargjhaveri.netspeed`): instant-speed deltas and formatting,
//! daily-usage formatting, and the notification text composition rules.
//! Android-only pieces (foreground-notification service, bitmap icons,
//! `TrafficStats`, `NetworkStatsManager`) are replaced by a pluggable
//! [`CounterSource`] and plain text rendering; see `PORTING.md`.

#[cfg(target_os = "android")]
mod jni_android;

pub mod render;
pub mod source;
pub mod speed;
pub mod usage;

pub use render::IndicatorSettings;
pub use source::{CounterSource, Error, ProcNetDev};
pub use speed::{DisplaySpeed, SpeedToShow, SpeedTracker, SpeedUnit};
pub use usage::{DailyUsage, SampleKind, UsageKind, UsageTracker, UsageUnit, UsageValue};
