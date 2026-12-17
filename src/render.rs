//! Notification text composition rules.
//!
//! Port of the portable text logic in `com.nisargjhaveri.netspeed.a`
//! (methods `c`, `d`, `e`, `f`, `g`). The Android bitmap icon and
//! `RemoteViews` layout have no equivalent here; a text terminal line
//! replaces the notification.

use std::fmt::Write as _;

use crate::speed::SpeedTracker;
use crate::usage::{UsageTracker, UsageUnit};
use crate::{SpeedToShow, SpeedUnit};

/// Fallback text when nothing is configured to show.
pub const HAVE_A_NICE_DAY: &str = "Have a nice day! :)";

/// Indicator display settings with the original service-code defaults.
///
/// Quirk preserved: the original code defaults `show_down_up_speed` to
/// `false`; the `true` in `preferences.xml` only takes effect after the
/// settings screen has been inflated once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndicatorSettings {
    /// Speed shown in the icon position.
    pub speed_to_show: SpeedToShow,
    /// Speed display unit.
    pub speed_unit: SpeedUnit,
    /// Daily-usage display unit.
    pub usage_unit: UsageUnit,
    /// Show daily mobile-data usage.
    pub show_daily_data: bool,
    /// Show daily Wi-Fi usage.
    pub show_daily_wifi: bool,
    /// Show download/upload speeds in the text.
    pub show_down_up_speed: bool,
}

impl Default for IndicatorSettings {
    fn default() -> Self {
        Self {
            speed_to_show: SpeedToShow::Total,
            speed_unit: SpeedUnit::BytesPerSecond,
            usage_unit: UsageUnit::Bytes1024,
            show_daily_data: false,
            show_daily_wifi: false,
            show_down_up_speed: false,
        }
    }
}

impl IndicatorSettings {
    /// Appends the download/upload segment (`Down: …    Up: …`) to `out`.
    fn write_down_up(&self, out: &mut String, speed: &SpeedTracker) {
        if !self.show_down_up_speed {
            return;
        }
        let down = speed.down();
        let up = speed.up();
        let _ = write!(
            out,
            "Down:\u{a0}{}\u{a0}{}    Up:\u{a0}{}\u{a0}{}",
            down.value, down.suffixed, up.value, up.suffixed
        );
    }

    /// Appends the untrimmed daily-usage segment (mirroring `a.g` before trim).
    fn write_usage_raw(&self, out: &mut String, usage: &UsageTracker) {
        if self.show_daily_data && usage.mobile().is_available() {
            let _ = write!(
                out,
                "Data:\u{a0}{}\u{a0}{}",
                usage.mobile().value,
                usage.mobile().suffixed
            );
        }
        out.push_str("    ");
        if self.show_daily_wifi && usage.wifi().is_available() {
            let _ = write!(
                out,
                "WiFi:\u{a0}{}\u{a0}{}",
                usage.wifi().value,
                usage.wifi().suffixed
            );
        }
    }

    /// Trims the segment appended since `start` in place (Java `trim()` semantics).
    fn trim_appended(out: &mut String, start: usize) {
        let segment = &out[start..];
        let leading = segment
            .chars()
            .take_while(|c| *c <= ' ')
            .map(char::len_utf8)
            .sum::<usize>();
        let trailing = segment
            .chars()
            .rev()
            .take_while(|c| *c <= ' ')
            .map(char::len_utf8)
            .sum::<usize>();
        if leading + trailing >= segment.len() {
            out.truncate(start);
            return;
        }
        if leading > 0 {
            out.drain(start..start + leading);
        }
        if trailing > 0 {
            let end = out.len() - trailing;
            out.truncate(end);
        }
    }

    /// Download/upload line, mirroring `a.d`:
    /// `Down: <v> <unit>    Up: <v> <unit>`, empty when disabled.
    #[must_use]
    pub fn down_up_line(&self, speed: &SpeedTracker) -> String {
        let mut text = String::with_capacity(48);
        self.write_down_up(&mut text, speed);
        text
    }

    /// Daily-usage line, mirroring `a.g`: enabled-and-available series joined
    /// by four spaces, trimmed; empty when nothing qualifies.
    #[must_use]
    pub fn usage_line(&self, usage: &UsageTracker) -> String {
        let mut text = String::with_capacity(48);
        self.write_usage_raw(&mut text, usage);
        Self::trim_appended(&mut text, 0);
        text
    }

    /// Combined notification text, mirroring `a.e`: usage line and
    /// down/up line joined by four spaces; the friendly fallback when empty.
    ///
    /// Builds into a single buffer (one allocation per call).
    #[must_use]
    pub fn notification_text(&self, speed: &SpeedTracker, usage: &UsageTracker) -> String {
        let mut out = String::with_capacity(96);
        self.write_usage_raw(&mut out, usage);
        Self::trim_appended(&mut out, 0);
        let usage_len = out.len();
        self.write_down_up(&mut out, speed);
        if out.is_empty() {
            return HAVE_A_NICE_DAY.to_string();
        }
        if usage_len > 0 && self.show_down_up_speed {
            out.insert_str(usage_len, "    ");
        }
        out
    }

    /// System-style content title, mirroring `a.f`.
    ///
    /// Quirk preserved: with any daily-usage flag on, the title is the usage
    /// line even when it is empty (both queries unavailable).
    #[must_use]
    pub fn content_title(&self, speed: &SpeedTracker, usage: &UsageTracker) -> String {
        if self.show_daily_data || self.show_daily_wifi {
            self.usage_line(usage)
        } else if self.show_down_up_speed {
            self.down_up_line(speed)
        } else {
            HAVE_A_NICE_DAY.to_string()
        }
    }

    /// System-style content text, mirroring `a.c`: present only when down/up
    /// speeds are shown *and* a daily-usage flag is on.
    #[must_use]
    pub fn content_text(&self, speed: &SpeedTracker) -> Option<String> {
        if !self.show_down_up_speed {
            return None;
        }
        if self.show_daily_data || self.show_daily_wifi {
            Some(self.down_up_line(speed))
        } else {
            None
        }
    }

    /// Applies these settings to a [`SpeedTracker`] and [`UsageTracker`],
    /// mirroring the `IndicatorService.E(Bundle)` wiring.
    pub fn apply(&self, speed: &mut SpeedTracker, usage: &mut UsageTracker) {
        speed.set_unit(self.speed_unit);
        usage.set_unit(self.usage_unit);
        usage.set_show(crate::UsageKind::Mobile, self.show_daily_data);
        usage.set_show(crate::UsageKind::Wifi, self.show_daily_wifi);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usage::{DailyUsage, SampleKind};

    fn tracker_at_2000_bps() -> SpeedTracker {
        let mut t = SpeedTracker::new();
        t.update(0, 0, 1_000);
        t.update(1_500, 500, 2_000); // down 1500 B/s, up 500 B/s
        t
    }

    fn usage_with_data() -> UsageTracker {
        let mut u = UsageTracker::new();
        u.set_show(crate::UsageKind::Mobile, true);
        u.set_show(crate::UsageKind::Wifi, true);
        u.update(
            DailyUsage {
                mobile: Some(2_048),
                wifi: None,
            },
            SampleKind::Regular,
        );
        u
    }

    #[test]
    fn defaults_show_have_a_nice_day() {
        let s = IndicatorSettings::default();
        let speed = tracker_at_2000_bps();
        let usage = UsageTracker::new();
        assert_eq!(s.notification_text(&speed, &usage), HAVE_A_NICE_DAY);
        assert_eq!(s.content_title(&speed, &usage), HAVE_A_NICE_DAY);
        assert_eq!(s.content_text(&speed), None);
        assert_eq!(s.down_up_line(&speed), "");
    }

    #[test]
    fn down_up_line_format() {
        let s = IndicatorSettings {
            show_down_up_speed: true,
            ..Default::default()
        };
        let speed = tracker_at_2000_bps();
        // Original format repeats value then suffixed: "Down: 2 2kB/s".
        assert_eq!(
            s.down_up_line(&speed),
            "Down:\u{a0}2\u{a0}2kB/s    Up:\u{a0}1\u{a0}1kB/s"
        );
        assert_eq!(
            s.notification_text(&speed, &UsageTracker::new()),
            s.down_up_line(&speed)
        );
    }

    #[test]
    fn usage_line_omits_unavailable_series() {
        let s = IndicatorSettings {
            show_daily_data: true,
            show_daily_wifi: true,
            ..Default::default()
        };
        let usage = usage_with_data();
        assert_eq!(s.usage_line(&usage), "Data:\u{a0}2.0\u{a0}2.0KiB");
    }

    #[test]
    fn combined_text_joins_usage_and_speeds() {
        let s = IndicatorSettings {
            show_daily_data: true,
            show_down_up_speed: true,
            ..Default::default()
        };
        let speed = tracker_at_2000_bps();
        let usage = usage_with_data();
        assert_eq!(
            s.notification_text(&speed, &usage),
            "Data:\u{a0}2.0\u{a0}2.0KiB    Down:\u{a0}2\u{a0}2kB/s    Up:\u{a0}1\u{a0}1kB/s"
        );
    }

    #[test]
    fn content_title_prefers_usage_line_when_daily_enabled() {
        let s = IndicatorSettings {
            show_daily_data: true,
            show_down_up_speed: true,
            ..Default::default()
        };
        let speed = tracker_at_2000_bps();
        // Wi-Fi unavailable + data available -> title is the data line only.
        assert_eq!(
            s.content_title(&speed, &usage_with_data()),
            "Data:\u{a0}2.0\u{a0}2.0KiB"
        );
        // Both unavailable -> empty title (preserved quirk of a.f).
        let empty = UsageTracker::new();
        assert_eq!(s.content_title(&speed, &empty), "");
    }

    #[test]
    fn content_text_requires_down_up_and_daily_flag() {
        let speed = tracker_at_2000_bps();
        let both = IndicatorSettings {
            show_daily_data: true,
            show_down_up_speed: true,
            ..Default::default()
        };
        assert_eq!(both.content_text(&speed), Some(both.down_up_line(&speed)));

        let speed_only = IndicatorSettings {
            show_down_up_speed: true,
            ..Default::default()
        };
        assert_eq!(speed_only.content_text(&speed), None);
        assert_eq!(
            speed_only.content_title(&speed, &UsageTracker::new()),
            speed_only.down_up_line(&speed)
        );
    }

    #[test]
    fn apply_wires_units_and_flags() {
        let s = IndicatorSettings {
            speed_unit: SpeedUnit::BitsPerSecond,
            usage_unit: UsageUnit::Bytes1000,
            show_daily_data: true,
            ..Default::default()
        };
        let mut speed = SpeedTracker::new();
        let mut usage = UsageTracker::new();
        s.apply(&mut speed, &mut usage);
        assert_eq!(speed.unit(), SpeedUnit::BitsPerSecond);
        assert_eq!(usage.unit(), UsageUnit::Bytes1000);
        assert!(usage.shows_mobile());
        assert!(!usage.shows_wifi());
    }
}
