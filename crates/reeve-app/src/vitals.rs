//! The machine's numbers in words, for every front end: sizes, rates, the
//! battery, the disk forecast and the history charts' captions. The TUI's
//! header and System panel and the window's header and Health page read
//! these, so both say the same thing.

use reeve_observer::report::{DiskTrend, Report, Stat};

/// `512M`, `3.4G`, `120G`, `1.8T`.
pub fn gib(bytes: u64) -> String {
    let g = bytes as f64 / (1u64 << 30) as f64;
    if g >= 1000.0 {
        format!("{:.1}T", g / 1024.0)
    } else if g >= 100.0 {
        format!("{g:.0}G")
    } else if g >= 1.0 {
        format!("{g:.1}G")
    } else {
        format!("{:.0}M", bytes as f64 / (1u64 << 20) as f64)
    }
}

/// `820B/s`, `14K/s`, `2.3M/s`.
pub fn rate(bps: f64) -> String {
    if bps >= 1e6 {
        format!("{:.1}M/s", bps / 1e6)
    } else if bps >= 1e3 {
        format!("{:.0}K/s", bps / 1e3)
    } else {
        format!("{bps:.0}B/s")
    }
}

/// The battery, as the header shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Battery {
    pub pct: u8,
    pub charging: bool,
    /// `⚡87%` charging, `▮87%` not.
    pub short: String,
    /// `Battery 87%, charging`.
    pub long: String,
}

/// From the sampler's (percent, status).
pub fn battery(b: &(u8, String)) -> Battery {
    let (pct, status) = (b.0, b.1.as_str());
    let charging = status == "Charging";
    let icon = if charging { "⚡" } else { "▮" };
    let state = match status {
        "" | "Unknown" => String::new(),
        "Not charging" => ", not charging".into(),
        s => format!(", {}", s.to_lowercase()),
    };
    Battery {
        pct,
        charging,
        short: format!("{icon}{pct}%"),
        long: format!("Battery {pct}%{state}"),
    }
}

/// A disk's trend over the report's window, in words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Forecast {
    /// `+1.2G`, `−300M`, or `—` when it barely moves.
    pub grows: String,
    /// `12 days`, `5 months`, `years`.
    pub full_in: String,
    /// Full within two months: worth a warning colour.
    pub soon: bool,
}

/// How fast `d` fills, and when it would be full.
pub fn forecast(d: &DiskTrend) -> Forecast {
    let grows = d.per_day * d.total as f64;
    let full_in = match d.days_to_full {
        Some(x) if x < 60.0 => format!("{x:.0} days"),
        Some(x) if x < 730.0 => format!("{:.0} months", x / 30.0),
        Some(_) | None => "years".to_string(),
    };
    Forecast {
        grows: if grows.abs() < 1e6 {
            "—".to_string()
        } else {
            format!(
                "{}{}",
                if grows < 0.0 { "−" } else { "+" },
                gib(grows.abs() as u64)
            )
        },
        soon: full_in.ends_with("days"),
        full_in,
    }
}

/// The temperature chart's caption: `avg 52 · peak 81°C`.
pub fn temp_caption(s: &Stat) -> String {
    format!("avg {:.0} · peak {:.0}°C", s.avg, s.max)
}

/// The fastest the network took data in over the report.
pub fn net_peak(r: &Report) -> f64 {
    r.points
        .iter()
        .filter_map(|(_, p)| p.map(|p| p.rx))
        .fold(0.0, f64::max)
}

/// The network chart's caption: `peak 2.3M/s`.
pub fn net_caption(r: &Report) -> String {
    format!("peak {}", rate(net_peak(r)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_rates_read_short() {
        assert_eq!(gib(512 << 20), "512M");
        assert_eq!(gib(3 << 30), "3.0G");
        assert_eq!(gib(120 << 30), "120G");
        assert_eq!(gib(1900u64 << 30), "1.9T");
        assert_eq!(rate(820.0), "820B/s");
        assert_eq!(rate(14_200.0), "14K/s");
        assert_eq!(rate(2_300_000.0), "2.3M/s");
    }

    #[test]
    fn the_battery_says_its_state() {
        let b = battery(&(87, "Charging".into()));
        assert_eq!(
            (b.short.as_str(), b.long.as_str()),
            ("⚡87%", "Battery 87%, charging")
        );
        assert!(b.charging);
        let b = battery(&(40, "Discharging".into()));
        assert_eq!(
            (b.short.as_str(), b.long.as_str()),
            ("▮40%", "Battery 40%, discharging")
        );
        assert_eq!(
            battery(&(100, "Not charging".into())).long,
            "Battery 100%, not charging"
        );
        assert_eq!(battery(&(5, String::new())).long, "Battery 5%");
    }

    fn trend(per_day: f64, days_to_full: Option<f64>) -> DiskTrend {
        DiskTrend {
            mount: "/".into(),
            now: 0.5,
            total: 100 << 30,
            used: 50 << 30,
            per_day,
            days_to_full,
            series: vec![],
        }
    }

    #[test]
    fn a_disk_forecast_says_how_fast_and_when() {
        let f = forecast(&trend(0.02, Some(25.0)));
        assert_eq!(f.grows, "+2.0G");
        assert_eq!(f.full_in, "25 days");
        assert!(f.soon);
        let f = forecast(&trend(0.001, Some(300.0)));
        assert_eq!(f.full_in, "10 months");
        assert!(!f.soon);
        let f = forecast(&trend(-0.01, None));
        assert_eq!(f.grows, "−1.0G");
        assert_eq!(f.full_in, "years");
        assert_eq!(forecast(&trend(0.0, None)).grows, "—");
    }
}
