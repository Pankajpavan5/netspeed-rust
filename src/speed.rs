//! Instant download/upload/total speed tracking and formatting.
//!
//! Port of `com.nisargjhaveri.netspeed.b`: each sample computes
//! `delta_bytes * 1000 / delta_ms` with truncating integer division, then
//! formats with decimal (1000-based) scaling.

/// Which speed the indicator icon displays.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum SpeedToShow {
    /// Download + upload combined.
    #[default]
    Total,
    /// Download only.
    Down,
    /// Upload only.
    Up,
}

impl SpeedToShow {
    /// Parses a preference value (`"total"`, `"down"`, `"up"`).
    ///
    /// Mirrors the original `c(String)` selection: anything other than
    /// `"up"` or `"down"` falls back to total.
    #[must_use]
    pub fn from_pref(value: &str) -> Self {
        match value {
            "up" => Self::Up,
            "down" => Self::Down,
            _ => Self::Total,
        }
    }
}

/// Bytes-per-second or bits-per-second display unit.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum SpeedUnit {
    /// Bytes per second (`B/s`), the original default.
    #[default]
    BytesPerSecond,
    /// Bits per second (`b/s`); the value is multiplied by 8 before scaling.
    BitsPerSecond,
}

impl SpeedUnit {
    /// Parses a preference value: only the exact string `"bps"` selects bits,
    /// matching the original `equals("bps")` check.
    #[must_use]
    pub fn from_pref(value: &str) -> Self {
        if value == "bps" {
            Self::BitsPerSecond
        } else {
            Self::BytesPerSecond
        }
    }

    #[must_use]
    const fn is_bits(self) -> bool {
        matches!(self, Self::BitsPerSecond)
    }
}

/// One formatted speed: the numeric part and the suffixed part.
///
/// Mirrors the original inner class `b.a` fields `a` (value) and `b`
/// (value + prefix + unit), e.g. `1.5` and `1.5MB/s`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplaySpeed {
    /// Numeric part only, e.g. `"1.5"` or the `"99+"` cap.
    pub value: String,
    /// Numeric part plus scaling prefix and unit, e.g. `"1.5MB/s"`.
    pub suffixed: String,
}

impl DisplaySpeed {
    fn new(value: String, suffixed: String) -> Self {
        Self { value, suffixed }
    }
}

const PREFIXES: [&str; 5] = ["", "k", "M", "G", "T"];
const CAP_VALUE: &str = "99+";

/// Java `Math.round(float)`: `floor(x + 0.5)` clamped to `i32` range,
/// unlike Rust's half-away-from-zero rounding.
fn java_round(x: f32) -> i64 {
    i64::from((f64::from(x) + 0.5).floor() as i32)
}

/// Formats a count of tenths the way Java's `String.valueOf(double)` would:
/// `15 -> "1.5"`, `10 -> "1.0"`.
fn format_tenths(tenths: i64) -> String {
    let sign = if tenths < 0 { "-" } else { "" };
    let abs = tenths.unsigned_abs();
    format!("{sign}{}.{}", abs / 10, abs % 10)
}

/// Formats a bytes-per-second rate exactly like the original `b.a.b(long)`.
///
/// Scaling divides by 1000 in `f32`; values render as integers when `>= 10`
/// or still in the first scale step, otherwise with one decimal. Values that
/// still need scaling past `T` render as `99+` plus the top prefix.
#[must_use]
pub fn format_speed(bytes_per_second: i64, unit: SpeedUnit) -> DisplaySpeed {
    let (value, suffix_unit) = if unit.is_bits() {
        // Saturating instead of Java's wrapping multiply; unreachable for real rates.
        (bytes_per_second.saturating_mul(8), "b/s")
    } else {
        (bytes_per_second, "B/s")
    };
    // Java divides in f64 and casts back to f32 after each step; direct f32
    // division double-rounds differently (e.g. 17_499_999 B/s -> 17 vs 18).
    let mut scaled = (value as f64 / 1000.0) as f32;
    let mut step: usize = 1;
    while scaled >= 1000.0 {
        scaled = (f64::from(scaled) / 1000.0) as f32;
        step += 1;
    }
    if step >= PREFIXES.len() {
        let suffixed = format!("{}{suffix_unit}", PREFIXES[PREFIXES.len() - 1]);
        return DisplaySpeed::new(CAP_VALUE.to_string(), suffixed);
    }
    let text = if scaled >= 10.0 || step <= 1 {
        java_round(scaled).to_string()
    } else {
        format_tenths(java_round(scaled * 10.0))
    };
    let suffixed = format!("{text}{}{suffix_unit}", PREFIXES[step]);
    DisplaySpeed::new(text, suffixed)
}

/// Computes speeds from cumulative byte counters sampled over time.
///
/// Port of `com.nisargjhaveri.netspeed.b`. The first constructor state
/// formats zero speeds (rendered as `0kB/s`, the original quirk).
#[derive(Debug, Clone)]
pub struct SpeedTracker {
    total: DisplaySpeed,
    down: DisplaySpeed,
    up: DisplaySpeed,
    prev: Option<(i128, i128, i64)>,
    unit: SpeedUnit,
    raw_total: i64,
    raw_down: i64,
    raw_up: i64,
}

impl Default for SpeedTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl SpeedTracker {
    /// Creates a tracker with zero speeds, formatted with the default unit.
    #[must_use]
    pub fn new() -> Self {
        let zero = format_speed(0, SpeedUnit::BytesPerSecond);
        Self {
            total: zero.clone(),
            down: zero.clone(),
            up: zero,
            prev: None,
            unit: SpeedUnit::BytesPerSecond,
            raw_total: 0,
            raw_down: 0,
            raw_up: 0,
        }
    }

    /// Sets the display unit and reformats the current speeds.
    pub fn set_unit(&mut self, unit: SpeedUnit) {
        self.unit = unit;
        self.reformat();
    }

    /// Display unit currently in use.
    #[must_use]
    pub const fn unit(&self) -> SpeedUnit {
        self.unit
    }

    /// Feeds one counter sample, mirroring `b.d(rx, tx)`.
    ///
    /// `now_ms` is any millisecond clock (epoch or monotonic); only deltas
    /// matter. The first sample only seeds the baseline and yields zero
    /// speeds. A non-positive elapsed time also yields zero speeds.
    pub fn update(&mut self, rx_bytes: u64, tx_bytes: u64, now_ms: i64) {
        let rx = i128::from(rx_bytes);
        let tx = i128::from(tx_bytes);
        let Some((prev_rx, prev_tx, prev_time_ms)) = self.prev else {
            self.prev = Some((rx, tx, now_ms));
            self.raw_total = 0;
            self.raw_down = 0;
            self.raw_up = 0;
            self.reformat();
            return;
        };
        let down_delta = rx - prev_rx;
        let up_delta = tx - prev_tx;
        let elapsed = now_ms - prev_time_ms;
        self.prev = Some((rx, tx, now_ms));
        let to_rate = |delta: i128| -> i64 {
            if elapsed > 0 {
                let rate = delta * 1000 / i128::from(elapsed);
                i64::try_from(rate).unwrap_or(if delta < 0 { i64::MIN } else { i64::MAX })
            } else {
                0
            }
        };
        self.raw_down = to_rate(down_delta);
        self.raw_up = to_rate(up_delta);
        self.raw_total = to_rate(down_delta + up_delta);
        self.reformat();
    }

    fn reformat(&mut self) {
        self.total = format_speed(self.raw_total, self.unit);
        self.down = format_speed(self.raw_down, self.unit);
        self.up = format_speed(self.raw_up, self.unit);
    }

    /// Combined (download + upload) formatted speed.
    #[must_use]
    pub const fn total(&self) -> &DisplaySpeed {
        &self.total
    }

    /// Download formatted speed.
    #[must_use]
    pub const fn down(&self) -> &DisplaySpeed {
        &self.down
    }

    /// Upload formatted speed.
    #[must_use]
    pub const fn up(&self) -> &DisplaySpeed {
        &self.up
    }

    /// Selects the speed to show in the indicator, mirroring `b.c(String)`.
    #[must_use]
    pub const fn selected(&self, which: SpeedToShow) -> &DisplaySpeed {
        match which {
            SpeedToShow::Up => &self.up,
            SpeedToShow::Down => &self.down,
            SpeedToShow::Total => &self.total,
        }
    }

    /// Raw `(total, down, up)` rates in bytes per second.
    #[must_use]
    pub const fn raw_speeds(&self) -> (i64, i64, i64) {
        (self.raw_total, self.raw_down, self.raw_up)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_rate_renders_0k() {
        let d = format_speed(0, SpeedUnit::BytesPerSecond);
        assert_eq!(d.value, "0", "value for {} B/s", 0);
        assert_eq!(d.suffixed, "0kB/s");
    }

    #[test]
    fn sub_kilo_rates_round_half_up() {
        // 500 B/s -> 0.5 kB/s -> Math.round -> 1 (first scale always integer).
        assert_eq!(
            format_speed(400, SpeedUnit::BytesPerSecond).suffixed,
            "0kB/s"
        );
        assert_eq!(
            format_speed(500, SpeedUnit::BytesPerSecond).suffixed,
            "1kB/s"
        );
        assert_eq!(
            format_speed(1_499, SpeedUnit::BytesPerSecond).suffixed,
            "1kB/s"
        );
        assert_eq!(
            format_speed(1_500, SpeedUnit::BytesPerSecond).suffixed,
            "2kB/s"
        );
    }

    #[test]
    fn integer_rendering_at_and_above_ten() {
        assert_eq!(
            format_speed(9_999, SpeedUnit::BytesPerSecond).suffixed,
            "10kB/s"
        );
        assert_eq!(
            format_speed(15_000, SpeedUnit::BytesPerSecond).suffixed,
            "15kB/s"
        );
        // No promotion past the scaling loop: 999.5k rounds to 1000k.
        assert_eq!(
            format_speed(999_500, SpeedUnit::BytesPerSecond).suffixed,
            "1000kB/s"
        );
    }

    #[test]
    fn one_decimal_only_for_mega_and_up() {
        assert_eq!(
            format_speed(1_500_000, SpeedUnit::BytesPerSecond).suffixed,
            "1.5MB/s"
        );
        assert_eq!(
            format_speed(9_990_000, SpeedUnit::BytesPerSecond).suffixed,
            "10.0MB/s"
        );
        assert_eq!(
            format_speed(1_500_000_000, SpeedUnit::BytesPerSecond).suffixed,
            "1.5GB/s"
        );
    }

    #[test]
    fn caps_at_99_plus_tera() {
        let d = format_speed(1_000_000_000_000_000, SpeedUnit::BytesPerSecond);
        assert_eq!(d.value, "99+");
        // Original quirk: the suffixed part excludes the "99+" (drawn separately).
        assert_eq!(d.suffixed, "TB/s");
    }

    #[test]
    fn bits_multiply_by_eight_before_scaling() {
        assert_eq!(
            format_speed(125, SpeedUnit::BitsPerSecond).suffixed,
            "1kb/s"
        );
        assert_eq!(
            format_speed(187_500, SpeedUnit::BitsPerSecond).suffixed,
            "1.5Mb/s"
        );
        assert_eq!(
            format_speed(1_000_000_000_000_000, SpeedUnit::BitsPerSecond).suffixed,
            "Tb/s"
        );
    }

    #[test]
    fn negative_rates_keep_sign() {
        // Java allows negative speeds after a counter reset; formatting keeps the sign.
        assert_eq!(
            format_speed(-15_000, SpeedUnit::BytesPerSecond).suffixed,
            "-15kB/s"
        );
    }

    #[test]
    fn tracker_starts_at_zero_and_computes_deltas() {
        let mut t = SpeedTracker::new();
        assert_eq!(t.total().suffixed, "0kB/s");
        t.update(0, 0, 1_000);
        assert_eq!(t.raw_speeds(), (0, 0, 0));
        t.update(1_500, 500, 2_000);
        assert_eq!(t.raw_speeds(), (2_000, 1_500, 500));
        assert_eq!(t.total().suffixed, "2kB/s");
        assert_eq!(t.down().suffixed, "2kB/s"); // 1.5 rounds up
        assert_eq!(t.up().suffixed, "1kB/s"); // 0.5 rounds up
        assert_eq!(t.selected(SpeedToShow::Down).suffixed, "2kB/s");
        assert_eq!(t.selected(SpeedToShow::Up).suffixed, "1kB/s");
        assert_eq!(t.selected(SpeedToShow::Total).suffixed, "2kB/s");
    }

    #[test]
    fn zero_elapsed_yields_zero_speeds() {
        let mut t = SpeedTracker::new();
        t.update(0, 0, 5_000);
        t.update(10_000, 10_000, 5_000);
        assert_eq!(t.raw_speeds(), (0, 0, 0));
    }

    #[test]
    fn elapsed_scales_the_rate() {
        let mut t = SpeedTracker::new();
        t.update(0, 0, 0);
        // 4000 bytes in 2000 ms -> 2000 B/s.
        t.update(4_000, 0, 2_000);
        assert_eq!(t.raw_speeds(), (2_000, 2_000, 0));
    }

    #[test]
    fn unit_switch_reformats_without_new_sample() {
        let mut t = SpeedTracker::new();
        t.update(0, 0, 1_000);
        t.update(187_500, 0, 2_000);
        t.set_unit(SpeedUnit::BitsPerSecond);
        assert_eq!(t.down().suffixed, "1.5Mb/s");
    }

    #[test]
    fn java_f64_division_before_f32_cast() {
        // Direct f32 division double-rounds these up; Java (f64 divide, cast
        // to f32 per step) renders one less.
        assert_eq!(
            format_speed(17_499_999, SpeedUnit::BytesPerSecond).suffixed,
            "17MB/s"
        );
        assert_eq!(
            format_speed(1_049_999_938, SpeedUnit::BytesPerSecond).suffixed,
            "1.1GB/s"
        );
    }

    #[test]
    fn first_sample_only_seeds_baseline() {
        // Monotonic-clock callers must not get a bogus first rate from now-0.
        let mut t = SpeedTracker::new();
        t.update(10_000_000, 0, 5_000);
        assert_eq!(t.raw_speeds(), (0, 0, 0));
        assert_eq!(t.total().suffixed, "0kB/s");
        t.update(10_002_000, 0, 6_000);
        assert_eq!(t.raw_speeds(), (2_000, 2_000, 0));
    }

    #[test]
    fn negative_rates_clamp_like_java_int_round() {
        // -3e12 B/s -> scaled -3e9 -> Java Math.round(float) saturates at i32::MIN.
        let d = format_speed(-3_000_000_000_000, SpeedUnit::BytesPerSecond);
        assert_eq!(d.value, "-2147483648");
        assert_eq!(d.suffixed, "-2147483648kB/s");
    }

    #[test]
    fn speed_to_show_pref_mapping() {
        assert_eq!(SpeedToShow::from_pref("total"), SpeedToShow::Total);
        assert_eq!(SpeedToShow::from_pref("down"), SpeedToShow::Down);
        assert_eq!(SpeedToShow::from_pref("up"), SpeedToShow::Up);
        assert_eq!(SpeedToShow::from_pref("bogus"), SpeedToShow::Total);
        assert_eq!(SpeedUnit::from_pref("bps"), SpeedUnit::BitsPerSecond);
        assert_eq!(SpeedUnit::from_pref("Bps"), SpeedUnit::BytesPerSecond);
        assert_eq!(SpeedUnit::from_pref(""), SpeedUnit::BytesPerSecond);
    }
}
