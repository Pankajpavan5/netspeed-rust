//! `netspeed` CLI: prints the NetSpeed-Indicator-style text line.
//!
//! Reads cumulative counters from `/proc/net/dev` (same columns Android's
//! `TrafficStats` totals aggregate), samples once per interval like the
//! original foreground service, and prints the composed line.

use std::io::{self, Write as _};
use std::process::ExitCode;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use netspeed::{
    CounterSource, DailyUsage, IndicatorSettings, ProcNetDev, SampleKind, SpeedTracker, SpeedUnit,
    UsageTracker, UsageUnit,
};

const USAGE: &str = "\
netspeed - network speed indicator (Rust port of NetSpeed Indicator 1.10.0)

Usage: netspeed [OPTIONS]

Options:
  --watch             print a line every interval until interrupted
  --interval-ms N     sampling interval in milliseconds (default 1000)
  --unit Bps|bps      speed unit: bytes/sec (default) or bits/sec
  --usage-unit U      daily usage unit: KiB (default), kB, or kb
  --daily             show daily usage (from process start on Linux; see PORTING.md)
  --iface NAME        only count interface NAME instead of summing all
  --dev PATH          read counters from PATH instead of /proc/net/dev
  -h, --help          show this help
";

#[derive(Debug)]
struct Args {
    watch: bool,
    interval_ms: u64,
    unit: Option<SpeedUnit>,
    usage_unit: Option<UsageUnit>,
    daily: bool,
    iface: Option<String>,
    dev: Option<String>,
}

fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut out = Args {
        watch: false,
        interval_ms: 1_000,
        unit: None,
        usage_unit: None,
        daily: false,
        iface: None,
        dev: None,
    };
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        let mut take_value = |name: &str| -> Result<String, String> {
            i += 1;
            args.get(i)
                .cloned()
                .ok_or_else(|| format!("{name} requires a value"))
        };
        match arg.as_str() {
            "--watch" => out.watch = true,
            "--daily" => out.daily = true,
            "--interval-ms" => {
                let v = take_value("--interval-ms")?;
                let parsed: u64 = v
                    .parse()
                    .map_err(|_| format!("--interval-ms expects a number, got {v:?}"))?;
                if parsed == 0 {
                    return Err("--interval-ms must be greater than 0".to_string());
                }
                out.interval_ms = parsed;
            }
            "--unit" => {
                let v = take_value("--unit")?;
                out.unit = Some(match v.as_str() {
                    "Bps" => SpeedUnit::BytesPerSecond,
                    "bps" => SpeedUnit::BitsPerSecond,
                    _ => return Err(format!("--unit expects Bps or bps, got {v:?}")),
                });
            }
            "--usage-unit" => {
                let v = take_value("--usage-unit")?;
                out.usage_unit =
                    Some(UsageUnit::from_pref(&v).ok_or_else(|| {
                        format!("--usage-unit expects KiB, kB, or kb, got {v:?}")
                    })?);
            }
            "--iface" => out.iface = Some(take_value("--iface")?),
            "--dev" => out.dev = Some(take_value("--dev")?),
            "-h" | "--help" => return Err(String::new()),
            other => return Err(format!("unknown option {other:?}")),
        }
        i += 1;
    }
    Ok(out)
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

fn run(args: &Args) -> Result<(), netspeed::Error> {
    let source = match &args.dev {
        Some(path) => ProcNetDev::with_path(path),
        None => ProcNetDev::new(),
    }
    .with_interface(args.iface.as_deref());

    let mut settings = IndicatorSettings {
        // Terminal default: always show the speeds (the Android service
        // code default is false; see PORTING.md).
        show_down_up_speed: true,
        show_daily_data: args.daily,
        ..IndicatorSettings::default()
    };
    if let Some(unit) = args.unit {
        settings.speed_unit = unit;
    }
    if let Some(unit) = args.usage_unit {
        settings.usage_unit = unit;
    }

    let mut speed = SpeedTracker::new();
    let mut usage = UsageTracker::new();
    settings.apply(&mut speed, &mut usage);

    let interval = Duration::from_millis(args.interval_ms);

    // Prime both trackers (mirrors the service's first-sample skip).
    let (rx, tx) = source.total_bytes()?;
    speed.update(rx, tx, now_ms());
    let baseline = (rx, tx);
    usage.update(
        DailyUsage {
            mobile: Some(0),
            wifi: None,
        },
        SampleKind::First,
    );
    std::thread::sleep(interval);

    let mut stdout = io::stdout().lock();
    loop {
        let (rx, tx) = match source.total_bytes() {
            Ok(pair) => pair,
            Err(e) if args.watch => {
                eprintln!("netspeed: {e}");
                std::thread::sleep(interval);
                continue;
            }
            Err(e) => return Err(e),
        };
        speed.update(rx, tx, now_ms());
        if args.daily {
            let used = rx
                .saturating_sub(baseline.0)
                .saturating_add(tx.saturating_sub(baseline.1));
            usage.update(
                DailyUsage {
                    mobile: Some(used),
                    wifi: None,
                },
                SampleKind::Regular,
            );
        }
        let line = settings.notification_text(&speed, &usage);
        if writeln!(stdout, "{line}").is_err() || stdout.flush().is_err() {
            return Ok(()); // broken pipe (e.g. `| head`): exit quietly
        }
        if !args.watch {
            break;
        }
        std::thread::sleep(interval);
    }
    Ok(())
}

fn main() -> ExitCode {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let args = match parse_args(&raw_args) {
        Ok(args) => args,
        Err(message) if message.is_empty() => {
            print!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(message) => {
            eprintln!("netspeed: {message}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("netspeed: {e}");
            ExitCode::FAILURE
        }
    }
}
