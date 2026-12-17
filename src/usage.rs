//! Daily mobile-data and Wi-Fi usage tracking and formatting.
//!
//! Port of `com.nisargjhaveri.netspeed.c`. The original queries
//! `NetworkStatsManager` for totals since local midnight; here the caller
//! supplies already-aggregated daily totals (see [`DailyUsage`]) and this
//! module keeps the original formatting, truncation, and availability rules.

/// Data-usage display unit: scaling base and bits-or-bytes choice.
///
/// Mirrors the original `k(String)` preference mapping.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum UsageUnit {
    /// Bytes, 1000-based (`kB`, `MB`, ...). Preference value `"kB"`.
    Bytes1000,
    /// Bits, 1000-based (`kb`, `Mb`, ...). Preference value `"kb"`.
    Bits1000,
    /// Bytes, 1024-based (`KiB`, `MiB`, ...), the original internal default.
    /// Preference value `"KiB"`.
    #[default]
    Bytes1024,
}

impl UsageUnit {
    /// Parses a preference value. Unknown values return `None`, mirroring the
    /// original `k(String)` which left the current unit unchanged.
    #[must_use]
    pub fn from_pref(value: &str) -> Option<Self> {
        match value {
            "kB" => Some(Self::Bytes1000),
            "kb" => Some(Self::Bits1000),
            "KiB" => Some(Self::Bytes1024),
            _ => None,
        }
    }

    const fn divisor(self) -> f32 {
        match self {
            Self::Bytes1000 | Self::Bits1000 => 1000.0,
            Self::Bytes1024 => 1024.0,
        }
    }

    const fn is_bits(self) -> bool {
        matches!(self, Self::Bits1000)
    }

    const fn prefixes(self) -> [&'static str; 5] {
        match self {
            Self::Bytes1000 | Self::Bits1000 => ["", "k", "M", "G", "T"],
            Self::Bytes1024 => ["", "Ki", "Mi", "Gi", "Ti"],
        }
    }
}

/// Which daily usage series a setting refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsageKind {
    /// Mobile data (original index 0).
    Mobile,
    /// Wi-Fi (original index 1).
    Wifi,
}

/// One formatted daily-usage value plus its availability flag.
///
/// Mirrors the original inner class `c.a`: `value`, `suffixed`, and the
/// `unavailable` flag. Unavailable values have empty strings; callers must
/// check [`UsageValue::is_available`] before displaying them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageValue {
    /// Numeric part only, e.g. `"1.23"` or the `"999+"` cap.
    pub value: String,
    /// Numeric part plus prefix and unit, e.g. `"1.23KiB"`.
    pub suffixed: String,
    /// Whether a real measurement backs this value.
    pub available: bool,
}

impl UsageValue {
    /// The unavailable placeholder (empty strings, `available == false`).
    #[must_use]
    pub fn unavailable() -> Self {
        Self {
            value: String::new(),
            suffixed: String::new(),
            available: false,
        }
    }

    /// Whether this value may be displayed. Mirrors original `d()` = `!unavailable`.
    #[must_use]
    pub const fn is_available(&self) -> bool {
        self.available
    }
}

impl Default for UsageValue {
    fn default() -> Self {
        Self::unavailable()
    }
}

const CAP_VALUE: &str = "999+";

/// Formats a count of hundredths the way Java's `String.valueOf(double)`
/// would for the magnitudes reachable here: `120 -> "1.2"`, `123 -> "1.23"`,
/// `100 -> "1.0"`, `50000 -> "500.0"`.
fn format_hundredths(hundredths: i64) -> String {
    let sign = if hundredths < 0 { "-" } else { "" };
    let abs = hundredths.unsigned_abs();
    let whole = abs / 100;
    let frac = abs % 100;
    if frac == 0 {
        format!("{sign}{whole}.0")
    } else if frac % 10 == 0 {
        format!("{sign}{whole}.{}", frac / 10)
    } else {
        format!("{sign}{whole}.{frac:02}")
    }
}

/// Formats a daily-usage byte count like the original `c.a.e(long)`.
///
/// Scaling divides in `f32` by the unit base; the result is *truncated*
/// (not rounded) to two decimals. Values past the top prefix render as
/// `999+` plus the top prefix.
#[must_use]
pub fn format_usage(bytes: u64, unit: UsageUnit) -> UsageValue {
    let suffix_unit = if unit.is_bits() { "b" } else { "B" };
    let prefixes = unit.prefixes();
    let raw = if unit.is_bits() {
        bytes.saturating_mul(8)
    } else {
        bytes
    };
    let mut scaled = raw as f32;
    let mut step: usize = 0;
    while scaled >= unit.divisor() {
        scaled /= unit.divisor();
        step += 1;
    }
    if step >= prefixes.len() {
        let suffixed = format!("{}{suffix_unit}", prefixes[prefixes.len() - 1]);
        return UsageValue {
            value: CAP_VALUE.to_string(),
            suffixed,
            available: true,
        };
    }
    // Java: (int)(scaled * 100f) truncates toward zero, then /100.0.
    let hundredths = (scaled * 100.0) as i64;
    let text = format_hundredths(hundredths);
    let suffixed = format!("{text}{}{suffix_unit}", prefixes[step]);
    UsageValue {
        value: text,
        suffixed,
        available: true,
    }
}

/// Whether the sample is the first after (re)starting, mirroring the
/// original `f(rx, tx, first)` flag that skips the daily-usage query once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SampleKind {
    /// First sample after start: daily usage is not refreshed.
    First,
    /// Any later sample: enabled usage series are refreshed.
    Regular,
}

/// Daily totals supplied by the caller, already aggregated since midnight.
///
/// `None` is a failed query (the original's `-1` result) and marks that
/// series unavailable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DailyUsage {
    /// Mobile-data bytes since midnight.
    pub mobile: Option<u64>,
    /// Wi-Fi bytes since midnight.
    pub wifi: Option<u64>,
}

/// Tracks which daily-usage series are shown and their formatted values.
///
/// Port of `com.nisargjhaveri.netspeed.c`. Both series start unavailable;
/// disabled series are never refreshed, exactly as in the original.
#[derive(Debug, Clone)]
pub struct UsageTracker {
    show_mobile: bool,
    show_wifi: bool,
    unit: UsageUnit,
    mobile: UsageValue,
    wifi: UsageValue,
    raw_mobile: Option<u64>,
    raw_wifi: Option<u64>,
}

impl Default for UsageTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl UsageTracker {
    /// Creates a tracker with both series hidden and unavailable, unit
    /// `Bytes1024` (the original's internal defaults).
    #[must_use]
    pub fn new() -> Self {
        Self {
            show_mobile: false,
            show_wifi: false,
            unit: UsageUnit::Bytes1024,
            mobile: UsageValue::unavailable(),
            wifi: UsageValue::unavailable(),
            raw_mobile: None,
            raw_wifi: None,
        }
    }

    /// Enables or disables one daily-usage series, mirroring `c.i(index, on)`.
    ///
    /// Disabling clears the stored value so no stale usage lingers.
    pub fn set_show(&mut self, kind: UsageKind, show: bool) {
        match kind {
            UsageKind::Mobile => {
                self.show_mobile = show;
                if !show {
                    self.raw_mobile = None;
                    self.mobile = UsageValue::unavailable();
                }
            }
            UsageKind::Wifi => {
                self.show_wifi = show;
                if !show {
                    self.raw_wifi = None;
                    self.wifi = UsageValue::unavailable();
                }
            }
        }
    }

    /// Whether the mobile-data series is enabled.
    #[must_use]
    pub const fn shows_mobile(&self) -> bool {
        self.show_mobile
    }

    /// Whether the Wi-Fi series is enabled.
    #[must_use]
    pub const fn shows_wifi(&self) -> bool {
        self.show_wifi
    }

    /// Sets the display unit, reformatting any stored values immediately.
    pub fn set_unit(&mut self, unit: UsageUnit) {
        self.unit = unit;
        if let Some(bytes) = self.raw_mobile {
            self.mobile = format_usage(bytes, unit);
        }
        if let Some(bytes) = self.raw_wifi {
            self.wifi = format_usage(bytes, unit);
        }
    }

    /// Display unit currently in use.
    #[must_use]
    pub const fn unit(&self) -> UsageUnit {
        self.unit
    }

    /// Applies a preference string as unit; unknown values leave the unit
    /// unchanged and return `false`.
    pub fn set_unit_from_pref(&mut self, value: &str) -> bool {
        match UsageUnit::from_pref(value) {
            Some(unit) => {
                self.set_unit(unit);
                true
            }
            None => false,
        }
    }

    /// Refreshes enabled series from daily totals, mirroring `c.f`.
    ///
    /// A [`SampleKind::First`] sample refreshes nothing. A failed query
    /// (`None`) marks that series unavailable.
    pub fn update(&mut self, daily: DailyUsage, sample: SampleKind) {
        if sample == SampleKind::First {
            return;
        }
        if self.show_mobile {
            self.raw_mobile = daily.mobile;
            self.mobile = daily.mobile.map_or_else(UsageValue::unavailable, |bytes| {
                format_usage(bytes, self.unit)
            });
        }
        if self.show_wifi {
            self.raw_wifi = daily.wifi;
            self.wifi = daily.wifi.map_or_else(UsageValue::unavailable, |bytes| {
                format_usage(bytes, self.unit)
            });
        }
    }

    /// Formatted mobile-data usage (unavailable until refreshed).
    #[must_use]
    pub const fn mobile(&self) -> &UsageValue {
        &self.mobile
    }

    /// Formatted Wi-Fi usage (unavailable until refreshed).
    #[must_use]
    pub const fn wifi(&self) -> &UsageValue {
        &self.wifi
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_bytes_renders_0_0() {
        let v = format_usage(0, UsageUnit::Bytes1024);
        assert_eq!(v.value, "0.0");
        assert_eq!(v.suffixed, "0.0B");
        assert!(v.is_available());
    }

    #[test]
    fn sub_unit_values_keep_decimal_point() {
        assert_eq!(format_usage(500, UsageUnit::Bytes1024).suffixed, "500.0B");
        assert_eq!(format_usage(999, UsageUnit::Bytes1000).suffixed, "999.0B");
    }

    #[test]
    fn binary_scaling_and_two_decimal_truncation() {
        assert_eq!(format_usage(1_024, UsageUnit::Bytes1024).suffixed, "1.0KiB");
        assert_eq!(format_usage(1_536, UsageUnit::Bytes1024).suffixed, "1.5KiB");
        assert_eq!(
            format_usage(1_000_000, UsageUnit::Bytes1024).suffixed,
            "976.56KiB"
        );
        // 1025 bytes = 1.0009.. KiB; Java truncates to 1.00, never rounds to 1.01.
        assert_eq!(format_usage(1_025, UsageUnit::Bytes1024).suffixed, "1.0KiB");
        assert_eq!(
            format_usage(1_700, UsageUnit::Bytes1024).suffixed,
            "1.66KiB"
        );
    }

    #[test]
    fn decimal_scaling_for_kb_units() {
        assert_eq!(format_usage(1_000, UsageUnit::Bytes1000).suffixed, "1.0kB");
        assert_eq!(format_usage(1_500, UsageUnit::Bytes1000).suffixed, "1.5kB");
        assert_eq!(
            format_usage(12_345_678, UsageUnit::Bytes1000).suffixed,
            "12.34MB"
        );
    }

    #[test]
    fn bits_multiply_by_eight() {
        assert_eq!(format_usage(125, UsageUnit::Bits1000).suffixed, "1.0kb");
        assert_eq!(format_usage(187_500, UsageUnit::Bits1000).suffixed, "1.5Mb");
    }

    #[test]
    fn caps_at_999_plus_top_prefix() {
        let v = format_usage(2_000_000_000_000_000, UsageUnit::Bytes1024);
        assert_eq!(v.value, "999+");
        // Original quirk: the suffixed part excludes the "999+".
        assert_eq!(v.suffixed, "TiB");
        assert_eq!(
            format_usage(2_000_000_000_000_000, UsageUnit::Bytes1000).suffixed,
            "TB"
        );
    }

    #[test]
    fn usage_unit_pref_mapping() {
        assert_eq!(UsageUnit::from_pref("kB"), Some(UsageUnit::Bytes1000));
        assert_eq!(UsageUnit::from_pref("kb"), Some(UsageUnit::Bits1000));
        assert_eq!(UsageUnit::from_pref("KiB"), Some(UsageUnit::Bytes1024));
        assert_eq!(UsageUnit::from_pref("bogus"), None);
        assert_eq!(UsageUnit::from_pref(""), None);
    }

    #[test]
    fn tracker_starts_unavailable() {
        let t = UsageTracker::new();
        assert!(!t.mobile().is_available());
        assert!(!t.wifi().is_available());
        assert_eq!(t.mobile().value, "");
        assert_eq!(t.unit(), UsageUnit::Bytes1024);
    }

    #[test]
    fn first_sample_skips_refresh() {
        let mut t = UsageTracker::new();
        t.set_show(UsageKind::Mobile, true);
        t.update(
            DailyUsage {
                mobile: Some(2_048),
                wifi: Some(1_024),
            },
            SampleKind::First,
        );
        assert!(!t.mobile().is_available());
    }

    #[test]
    fn enabled_series_refresh_disabled_do_not() {
        let mut t = UsageTracker::new();
        t.set_show(UsageKind::Mobile, true);
        t.update(
            DailyUsage {
                mobile: Some(2_048),
                wifi: Some(1_024),
            },
            SampleKind::Regular,
        );
        assert_eq!(t.mobile().suffixed, "2.0KiB");
        assert!(!t.wifi().is_available()); // never enabled -> never queried
    }

    #[test]
    fn failed_query_marks_unavailable() {
        let mut t = UsageTracker::new();
        t.set_show(UsageKind::Mobile, true);
        t.update(
            DailyUsage {
                mobile: Some(2_048),
                wifi: None,
            },
            SampleKind::Regular,
        );
        assert!(t.mobile().is_available());
        t.update(
            DailyUsage {
                mobile: None,
                wifi: None,
            },
            SampleKind::Regular,
        );
        assert!(!t.mobile().is_available());
    }

    #[test]
    fn unit_change_reformats_stored_values() {
        let mut t = UsageTracker::new();
        t.set_show(UsageKind::Mobile, true);
        t.update(
            DailyUsage {
                mobile: Some(2_048),
                wifi: None,
            },
            SampleKind::Regular,
        );
        assert_eq!(t.mobile().suffixed, "2.0KiB");
        t.set_unit(UsageUnit::Bytes1000);
        assert_eq!(t.mobile().suffixed, "2.04kB");
    }

    #[test]
    fn disabling_series_clears_stored_value() {
        let mut t = UsageTracker::new();
        t.set_show(UsageKind::Mobile, true);
        t.update(
            DailyUsage {
                mobile: Some(2_048),
                wifi: None,
            },
            SampleKind::Regular,
        );
        assert!(t.mobile().is_available());
        t.set_show(UsageKind::Mobile, false);
        assert!(!t.mobile().is_available());
    }

    #[test]
    fn unknown_unit_pref_keeps_current_unit() {
        let mut t = UsageTracker::new();
        assert!(!t.set_unit_from_pref("bogus"));
        assert_eq!(t.unit(), UsageUnit::Bytes1024);
        assert!(t.set_unit_from_pref("kB"));
        assert_eq!(t.unit(), UsageUnit::Bytes1000);
    }
}
