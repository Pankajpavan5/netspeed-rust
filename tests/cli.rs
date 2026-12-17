//! End-to-end checks of the `netspeed` binary against a fixture counter file.

use std::process::Command;

const FIXTURE: &str = "\
Inter-|   Receive                                                |  Transmit
 face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed
  lo: 1000    10    0    0    0     0          0         0     2000    20    0    0    0     0       0          0
wlan0: 3000    30    0    0    0     0          0         0     4000    40    0    0    0     0       0          0
";

fn fixture_path() -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("netspeed-cli-test-{}.dev", std::process::id()));
    std::fs::write(&path, FIXTURE).expect("write fixture");
    path
}

#[test]
fn single_shot_prints_speed_line() {
    let dev = fixture_path();
    let out = Command::new(env!("CARGO_BIN_EXE_netspeed"))
        .args([
            "--dev",
            dev.to_str().expect("path is utf-8"),
            "--interval-ms",
            "10",
        ])
        .output()
        .expect("run netspeed");
    let _ = std::fs::remove_file(&dev);
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    // Static counters -> zero delta speeds on the one printed line.
    // Original format repeats value then suffixed: "Down: 0 0kB/s".
    assert!(
        stdout.contains("Down:\u{a0}0\u{a0}0kB/s"),
        "stdout: {stdout}"
    );
    assert!(stdout.contains("Up:\u{a0}0\u{a0}0kB/s"), "stdout: {stdout}");
}

#[test]
fn missing_counter_file_fails_loudly() {
    let out = Command::new(env!("CARGO_BIN_EXE_netspeed"))
        .args(["--dev", "/nonexistent/netspeed-dev", "--interval-ms", "10"])
        .output()
        .expect("run netspeed");
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("/nonexistent/netspeed-dev"),
        "stderr: {stderr}"
    );
}

#[test]
fn zero_interval_is_rejected() {
    let out = Command::new(env!("CARGO_BIN_EXE_netspeed"))
        .args(["--interval-ms", "0"])
        .output()
        .expect("run netspeed");
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("greater than 0"));
}

#[test]
fn bogus_unit_is_rejected() {
    let out = Command::new(env!("CARGO_BIN_EXE_netspeed"))
        .args(["--unit", "bsp"])
        .output()
        .expect("run netspeed");
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("--unit expects"));
}

#[test]
fn unknown_option_exits_with_usage() {
    let out = Command::new(env!("CARGO_BIN_EXE_netspeed"))
        .arg("--bogus")
        .output()
        .expect("run netspeed");
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("unknown option"));
}
