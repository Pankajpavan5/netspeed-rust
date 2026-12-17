//! Cumulative byte counters.
//!
//! The original reads Android `TrafficStats.getTotalRxBytes()` /
//! `getTotalTxBytes()`. On Linux the equivalent is `/proc/net/dev`
//! (columns 1 and 9 per interface). Android blocks that file for apps
//! without extra privileges, so there the read returns [`Error::Io`];
//! callers may plug in any other [`CounterSource`].

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

/// Failure to read or parse cumulative counters.
#[derive(Debug)]
pub enum Error {
    /// The counter file could not be read.
    Io {
        /// Path that could not be read.
        path: PathBuf,
        /// Underlying I/O error.
        source: std::io::Error,
    },
    /// A line did not match the expected counter format.
    Parse {
        /// Offending line.
        line: String,
    },
    /// The requested interface does not appear in the counter file.
    InterfaceNotFound {
        /// Interface name that was looked for.
        name: String,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, source } => write!(f, "reading {}: {source}", path.display()),
            Self::Parse { line } => write!(f, "malformed counter line: {line:?}"),
            Self::InterfaceNotFound { name } => write!(f, "interface not found: {name}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::Parse { .. } | Self::InterfaceNotFound { .. } => None,
        }
    }
}

/// Source of cumulative `(rx_bytes, tx_bytes)` totals.
pub trait CounterSource {
    /// Returns the current cumulative received and transmitted bytes.
    ///
    /// # Errors
    /// Returns [`Error`] when counters cannot be read or parsed.
    fn total_bytes(&self) -> Result<(u64, u64), Error>;
}

/// Parses `/proc/net/dev` content, summing all interfaces or just one.
///
/// The first two lines are headers and are skipped. Each data line is
/// `iface: rx_bytes rx_packets ... tx_bytes ...`.
///
/// # Errors
/// Returns [`Error::Parse`] for a data line with fewer than 9 fields or
/// non-numeric byte fields, and [`Error::InterfaceNotFound`] when
/// `only_interface` names an interface absent from the text.
pub fn parse_proc_net_dev(text: &str, only_interface: Option<&str>) -> Result<(u64, u64), Error> {
    let mut rx_total: u64 = 0;
    let mut tx_total: u64 = 0;
    let mut found = only_interface.is_none();
    for line in text.lines().skip(2) {
        let (iface, rest) = line.split_once(':').ok_or_else(|| Error::Parse {
            line: line.to_string(),
        })?;
        if only_interface.is_some_and(|want| iface.trim() != want) {
            continue;
        }
        found = true;
        let mut fields = rest.split_whitespace();
        let rx: u64 = fields
            .next()
            .and_then(|f| f.parse().ok())
            .ok_or_else(|| Error::Parse {
                line: line.to_string(),
            })?;
        // Skip rx_packets, rx_errs, rx_drop, rx_fifo, rx_frame,
        // rx_compressed, rx_multicast, tx_packets.
        for _ in 0..7 {
            fields.next();
        }
        let tx: u64 = fields
            .next()
            .and_then(|f| f.parse().ok())
            .ok_or_else(|| Error::Parse {
                line: line.to_string(),
            })?;
        rx_total = rx_total.saturating_add(rx);
        tx_total = tx_total.saturating_add(tx);
    }
    if let Some(name) = only_interface.filter(|_| !found) {
        return Err(Error::InterfaceNotFound {
            name: name.to_string(),
        });
    }
    Ok((rx_total, tx_total))
}

/// [`CounterSource`] backed by a `/proc/net/dev`-format file.
#[derive(Debug, Clone)]
pub struct ProcNetDev {
    path: PathBuf,
    interface: Option<String>,
}

impl Default for ProcNetDev {
    fn default() -> Self {
        Self::new()
    }
}

impl ProcNetDev {
    /// Creates a source reading `/proc/net/dev`, all interfaces summed.
    #[must_use]
    pub fn new() -> Self {
        Self {
            path: PathBuf::from("/proc/net/dev"),
            interface: None,
        }
    }

    /// Creates a source reading `path` (same format as `/proc/net/dev`).
    #[must_use]
    pub fn with_path(path: impl AsRef<Path>) -> Self {
        Self {
            path: path.as_ref().to_path_buf(),
            interface: None,
        }
    }

    /// Restricts the source to one interface (e.g. `"wlan0"`); `None` sums all.
    #[must_use]
    pub fn with_interface(mut self, interface: Option<&str>) -> Self {
        self.interface = interface.map(str::to_string);
        self
    }
}

impl CounterSource for ProcNetDev {
    fn total_bytes(&self) -> Result<(u64, u64), Error> {
        let text = fs::read_to_string(&self.path).map_err(|source| Error::Io {
            path: self.path.clone(),
            source,
        })?;
        parse_proc_net_dev(&text, self.interface.as_deref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
Inter-|   Receive                                                |  Transmit
 face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed
    lo: 1000    10    0    0    0     0          0         0     2000    20    0    0    0     0       0          0
wlan0: 3000    30    0    0    0     0          0         0     4000    40    0    0    0     0       0          0
 eth0: 5000000 5000    0    0    0     0          0         0  6000000  6000    0    0    0     0       0          0
";

    #[test]
    fn sums_all_interfaces() {
        let (rx, tx) = parse_proc_net_dev(SAMPLE, None).expect("sample parses");
        assert_eq!((rx, tx), (5_004_000, 6_006_000));
    }

    #[test]
    fn filters_to_one_interface() {
        let (rx, tx) = parse_proc_net_dev(SAMPLE, Some("wlan0")).expect("sample parses");
        assert_eq!((rx, tx), (3_000, 4_000));
        match parse_proc_net_dev(SAMPLE, Some("missing")) {
            Err(Error::InterfaceNotFound { name }) => assert_eq!(name, "missing"),
            other => panic!("expected InterfaceNotFound, got {other:?}"),
        }
    }

    #[test]
    fn malformed_lines_error() {
        assert!(parse_proc_net_dev("h1\nh2\nno-colon-here\n", None).is_err());
        assert!(parse_proc_net_dev("h1\nh2\n  lo: abc def\n", None).is_err());
        assert!(parse_proc_net_dev("h1\nh2\n  lo: 1 2 3\n", None).is_err());
    }

    #[test]
    fn missing_file_is_io_error() {
        let src = ProcNetDev::with_path("/nonexistent/netspeed-dev");
        match src.total_bytes() {
            Err(Error::Io { path, .. }) => assert_eq!(path, Path::new("/nonexistent/netspeed-dev")),
            other => panic!("expected Io error, got {other:?}"),
        }
    }
}
