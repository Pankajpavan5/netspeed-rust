# Porting notes: NetSpeed Indicator 1.10.0 (Java/Android) → Rust

Source: `com.nisargjhaveri.netspeed_1.10.0-27_minAPI23(nodpi)_apkmirror.com.apk`,
decompiled with apktool 3.0.3 (smali) and jadx. Portable core ported:
classes `b` (speed), `c` (daily usage), the text-composition methods of `a`,
and counter reading. Android-only UI/service machinery replaced by a CLI;
details under *Deliberate differences*.

## API mapping

| Original (Java) | Rust |
|---|---|
| `b.d(rx, tx)` delta → rate `bytes*1000/elapsed_ms` | `SpeedTracker::update(rx, tx, now_ms)` |
| `b.a.b(rate)` formatting (value + suffixed) | `format_speed(rate, SpeedUnit) -> DisplaySpeed { value, suffixed }` |
| `b.c("up"/"down"/other)` selection | `SpeedTracker::selected(SpeedToShow)` / `SpeedToShow::from_pref` |
| `b.e(boolean)` bits flag (`equals("bps")`) | `SpeedUnit::from_pref` (`"bps"` → bits, else bytes) |
| `c.a.e(bytes)` usage formatting | `format_usage(bytes, UsageUnit) -> UsageValue` |
| `c.k("kB"/"kb"/"KiB")` unit switch, unknown = no-op | `UsageUnit::from_pref -> Option`, `UsageTracker::set_unit_from_pref` |
| `c.i(0/1, on)` enable/disable series | `UsageTracker::set_show(UsageKind, bool)` |
| `c.f(rx, tx, first)` refresh, skip on first sample | `UsageTracker::update(DailyUsage, SampleKind)` |
| `c.a.c()` mark unavailable / `d()` availability check | `UsageValue::unavailable()` / `is_available()` |
| `a.d` down/up line, `a.g` usage line, `a.e` combined text, `a.f` title, `a.c` text | `IndicatorSettings::{down_up_line, usage_line, notification_text, content_title, content_text}` |
| `TrafficStats.getTotalRxBytes/TxBytes` (1 s polling in `IndicatorService$) | `CounterSource` trait; `ProcNetDev` reads `/proc/net/dev` |
| `IndicatorService` 1 s `Handler` loop | CLI `--watch` loop (`src/main.rs`) |
| `NetworkStatsManager.querySummaryForDevice(type, sub, midnight, MAX)` | Caller-supplied `DailyUsage` (already aggregated since midnight) |

## Test mapping

The original ships no tests; characterization tests were written from the
decompiled behavior. Rust tests (35 unit + 3 CLI integration):

Speed (`src/speed.rs`): zero rate `0kB/s`; sub-kilo half-up rounding
(400→`0kB/s`, 500→`1kB/s`); integer rendering ≥10 and at first scale
(999500→`1000kB/s`); one-decimal only from mega up (`1.5MB/s`, `10.0MB/s`);
`99+` cap; bits ×8 before scaling; negative-rate sign; tracker delta math;
zero-elapsed → zeros; elapsed scaling; unit switch reformats; pref mapping.

Usage (`src/usage.rs`): `0.0B`; sub-unit values keep `.0` (`500.0B`);
1024/1000 scaling; two-decimal **truncation** (1025 B → `1.0KiB`, not `1.01`);
bits ×8; `999+` cap; pref mapping incl. unknown → unchanged; starts
unavailable; first-sample skip; disabled series never refresh; failed query
(`None`, original `-1`) → unavailable.

Render (`src/render.rs`): defaults → `Have a nice day! :)`; down/up line
format (value repeated with suffixed); usage line omits unavailable series;
combined join; title prefers usage line when any daily flag is on; content
text only when down/up **and** a daily flag; `apply` wiring.

Source (`src/source.rs`): parse sample `/proc/net/dev`, sum all interfaces,
filter to one interface, malformed lines error, missing file is `io` error.

CLI (`tests/cli.rs`): single-shot prints the line; missing counter file
fails loudly with the path; unknown option exits 2 with usage.

## Deliberate differences

- **No Android platform APIs.** Foreground notification, 96×96 bitmap icon
  (`a.b`), `RemoteViews`, channels, JobScheduler restart, boot receivers,
  runtime-permission dialogs, settings UI, and Google Play billing are not
  ported. Output is a text line (CLI stdout) with identical wording.
- **Counter source.** Android `TrafficStats` totals have no userspace
  equivalent on this device: `/proc/net/dev` returns `Permission denied`
  (verified by running the binary here). `ProcNetDev` works on ordinary
  Linux; other sources plug into `CounterSource`.
- **Daily usage aggregation.** `NetworkStatsManager` sums since local
  midnight per network type/subscriber. The port takes those totals as
  input (`DailyUsage`); the CLI's `--daily` approximates them as the delta
  since process start (single combined series, no mobile/Wi-Fi split).
- **Integer safety.** Java `long` overflow wraps; Rust uses saturating
  arithmetic for ×8 and `i128` deltas. Unreachable for realistic rates.
- **Unknown usage unit keeps current unit** (original `k()` early-return);
  the CLI validates `--usage-unit` and rejects unknown values instead.
- **CLI defaults.** The terminal binary defaults to showing down/up speeds;
  the library keeps the service-code default (`false`, see quirks).

## Preserved quirks

- Fresh trackers format zero speed as `0kB/s` (first scale is always `k`).
- First-scale speeds are always integers, rounding half-up via Java
  `Math.round` semantics (`floor(x + 0.5)` in `f32`), e.g. 500 B/s → `1kB/s`,
  999500 B/s → `1000kB/s` (no promotion to the next prefix).
- One decimal appears only from the mega step up and below 10 (`1.5MB/s`,
  `10.0MB/s`); Java `Double.toString` forms (`1.0`, `9.9`) are reproduced.
- Capped values split across fields: value `99+`/`999+`, suffixed part
  *without* the cap (`TB/s`, `TiB`) — the icon drew them on separate lines.
- Notification lines repeat value then suffixed form: `Down: 2 2kB/s`.
- Usage values truncate (never round) to two decimals and keep a decimal
  point (`500.0B`, `976.56KiB`).
- Usage formatting uses `f32` scaling exactly like the original, including
  its precision loss on multi-GB values.
- Daily-usage first sample after start is skipped (`SampleKind::First`).
- `a.f` title quirk: with a daily-usage flag on, the title is the usage
  line even when empty (both queries failed).
- `a.c` text quirk: content text exists only when down/up speeds **and** a
  daily-usage flag are both on.
- `showDownUpSpeed` code default is `false` although `preferences.xml`
  declares `true` (the XML default only persists once the settings screen
  is inflated; the service reads the bundle directly).
- Strings use NBSP (`U+00A0`) around `%s` placeholders, as in `strings.xml`;
  inter-segment joins use four ASCII spaces; fallback text is
  `Have a nice day! :)`.

Out of scope / not ported: `AboutActivity`, `SupportUsActivity` (in-app
purchase flow), `IndicatorServiceHelper` job scheduling, battery-optimization
and usage-access permission flows, non-English `strings.xml` locales.

## Post-review fixes (ponytail-review)

Applied before the Android build; see review findings by number:

1. Speed scaling now divides in `f64` and casts to `f32` per step, exactly
   like Java (`(float)(j/1000.0d)`). Direct `f32` division double-rounded:
   17,499,999 B/s rendered `18MB/s` instead of Java's `17MB/s`;
   1,049,999,938 B/s rendered `1.0GB/s` instead of `1.1GB/s`.
2. `SpeedTracker` seeds its baseline on the first sample
   (`prev: Option<…>`) instead of computing `now_ms - 0`; monotonic clocks
   (`elapsedRealtime`, `Instant`) are now safe.
3. `--interval-ms 0` rejected (was a busy-loop).
4. CLI writes through a locked, flushed stdout and exits quietly on broken
   pipe instead of panicking.
5. `--iface <missing>` now errors (`InterfaceNotFound`) instead of silently
   reading zero traffic.
6. `UsageTracker` stores raw bytes: unit changes reformat immediately,
   disabling a series clears its stale value.
7. `java_round` clamps to Java `Math.round(float)` `i32` saturation;
   negative rate overflow clamps to `i64::MIN`, not `MAX`.
8. Render composition builds into one buffer (one allocation per tick
   instead of ~7 intermediate strings).
9. `--unit` validates `Bps`/`bps` in the CLI (library keeps Java fallback).
10. `--watch` logs transient read errors and continues; the priming read
    and single-shot mode still fail fast.
11. Release profile strips symbols.

## Verification

Toolchain: cargo/rustc 1.100.1 on this device. `CARGO_TARGET_DIR` pointed at
`$TMPDIR` because phone storage is `noexec` (test binaries cannot run there).

- `cargo fmt` — clean.
- `cargo test` — 40 unit + 5 integration tests pass (after review fixes).
- `cargo clippy --all-targets -- -D warnings` — clean (pedantic enabled in
  `Cargo.toml`, with cast lints allowed for the deliberate `f32` formatting).
- `cargo doc --no-deps` — builds without broken-link warnings.
- No `unsafe` anywhere (`grep -rn unsafe src/` → only doc references).
- Real binary (release): on this device exits 1 with
  `netspeed: reading /proc/net/dev: Permission denied (os error 13)`;
  against a fixture file with rising counters, `--watch` printed live lines
  such as `Down: 12 12MB/s    Up: 4.0 4.0MB/s` and, with `--daily`,
  `Data: 15.25 15.25MiB    Down: …` (daily ≈ since process start, per above).

Differential testing against the Android app itself was not possible (no
Android runtime for the original here); formatting expectations were derived
from the decompiled code and cross-checked by hand/probe where `f32`
arithmetic made them non-obvious.
