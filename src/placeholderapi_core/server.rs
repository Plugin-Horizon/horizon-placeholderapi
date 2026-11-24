//! The built-in `server` expansion: `%server_<name>%`, and `%server_time_<pattern>%` for the local
//! time in a Java `SimpleDateFormat`-style pattern (see `timefmt`).
//!
//! As with `player`, PlaceholderAPI's own copy is an eCloud expansion whose formats are not in its
//! repository; the formats here follow the names (README.md, "Built-in placeholders").

use super::expansion::Expansion;
use super::snapshot::Live;
use super::timefmt;
use super::{BUILTIN_AUTHOR, VERSION};

pub const IDENTIFIER: &str = "server";

/// The server's name as the placeholders report it.
pub const SERVER_NAME: &str = "Horizon";

const PLACEHOLDERS: &[&str] = &["name", "online", "max_players", "motd", "tps", "tps_1", "tps_5", "tps_15", "tps_colored", "tps_1_colored", "tps_5_colored", "tps_15_colored", "uptime", "unique_joins", "time_<pattern>"];

/// The current time: milliseconds since the epoch, and the offset east of UTC in seconds.
pub type Clock = Box<dyn Fn() -> (i64, i32) + Send + Sync>;

pub struct ServerExpansion {
    live: Live,
    clock: Clock,
}

impl ServerExpansion {
    pub fn new(live: Live, clock: Clock) -> ServerExpansion {
        ServerExpansion { live, clock }
    }
}

impl Expansion for ServerExpansion {
    fn identifier(&self) -> &str {
        IDENTIFIER
    }

    fn author(&self) -> &str {
        BUILTIN_AUTHOR
    }

    fn version(&self) -> &str {
        VERSION
    }

    fn placeholders(&self) -> Vec<String> {
        PLACEHOLDERS.iter().map(|p| format!("%server_{p}%")).collect()
    }

    fn on_request(&self, _player: Option<u128>, params: &str) -> Option<String> {
        if let Some(pattern) = params.strip_prefix("time_") {
            let (epoch_ms, offset) = (self.clock)();
            return timefmt::format(pattern, epoch_ms, offset);
        }
        let snap = self.live.lock().unwrap_or_else(|e| e.into_inner());
        Some(match params {
            "name" => SERVER_NAME.to_owned(),
            "online" => snap.online().to_string(),
            "max_players" => snap.max_players.to_string(),
            "motd" => snap.motd.clone(),
            "tps" => format!("{:.2}", snap.tps),
            "tps_1" | "tps_5" | "tps_15" => tps_text(snap.tps_average(window(params)), false),
            "tps_colored" => tps_text(snap.tps, true),
            "tps_1_colored" | "tps_5_colored" | "tps_15_colored" => {
                tps_text(snap.tps_average(window(params)), true)
            }
            "uptime" => {
                let (now, _) = (self.clock)();
                let started = if snap.started_ms == 0 { now } else { snap.started_ms };
                time_text((now - started).max(0) / 1000)
            }
            "unique_joins" => snap.seen.len().to_string(),
            _ => return None,
        })
    }
}

/// Seconds of samples behind `tps_1`, `tps_5` and `tps_15` (and their `_colored` forms).
fn window(params: &str) -> usize {
    let minutes: usize = params.split('_').nth(1).and_then(|m| m.parse().ok()).unwrap_or(1);
    minutes * 60
}

/// A tps value capped at 20 and rounded to two decimals; with `colored`, green above 18, yellow
/// above 16, red below (legacy section-sign codes, as the eCloud expansion writes them).
fn tps_text(tps: f64, colored: bool) -> String {
    let tps = tps.min(20.0);
    let text = format!("{tps:.2}");
    if !colored {
        return text;
    }
    let colour = if tps > 18.0 { "\u{a7}a" } else if tps > 16.0 { "\u{a7}e" } else { "\u{a7}c" };
    format!("{colour}{text}")
}

/// PlaceholderAPI's `TimeUtil.getTime`: `1d 2h 3m 4s`, a unit left out when it is zero.
pub fn time_text(seconds: i64) -> String {
    let (minutes, secs) = (seconds / 60, seconds % 60);
    let (hours, minutes) = (minutes / 60, minutes % 60);
    let (days, hours) = (hours / 24, hours % 24);
    [(days, "d"), (hours, "h"), (minutes, "m"), (secs, "s")]
        .iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, u)| format!("{n}{u}"))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::snapshot::{PlayerSnap, Snapshot};
    use std::sync::{Arc, Mutex};

    const NEW_YEAR: i64 = 1_704_067_200_000;

    fn expansion(snap: Snapshot) -> ServerExpansion {
        let live: Live = Arc::new(Mutex::new(snap));
        let clock: Clock = Box::new(|| (NEW_YEAR, 0));
        ServerExpansion::new(live, clock)
    }

    fn two_online() -> Snapshot {
        Snapshot {
            players: vec![PlayerSnap::new(1, "A"), PlayerSnap::new(2, "B")],
            tps: 19.5,
            max_players: 50,
            motd: "&aA Horizon server".into(),
            ..Snapshot::default()
        }
    }

    #[test]
    fn the_server_values() {
        let e = expansion(two_online());
        assert_eq!(e.on_request(None, "name").unwrap(), "Horizon");
        assert_eq!(e.on_request(None, "online").unwrap(), "2");
        assert_eq!(e.on_request(None, "max_players").unwrap(), "50");
        assert_eq!(e.on_request(None, "motd").unwrap(), "&aA Horizon server");
        assert_eq!(e.on_request(None, "tps").unwrap(), "19.50");
    }

    #[test]
    fn the_server_values_do_not_need_a_player() {
        let e = expansion(two_online());
        assert!(e.on_request(Some(1), "online").is_some());
        assert!(e.on_request(None, "online").is_some());
    }

    #[test]
    fn time_uses_the_clock() {
        let e = expansion(Snapshot::default());
        assert_eq!(e.on_request(None, "time_yyyy-MM-dd HH:mm").unwrap(), "2024-01-01 00:00");
        assert_eq!(e.on_request(None, "time_").unwrap(), "");
        assert_eq!(e.on_request(None, "time_x"), None);
    }

    #[test]
    fn time_without_its_underscore_is_unknown() {
        let e = expansion(Snapshot::default());
        assert_eq!(e.on_request(None, "time"), None);
    }

    #[test]
    fn an_unknown_server_parameter_is_left_alone() {
        let e = expansion(Snapshot::default());
        assert_eq!(e.on_request(None, "ram"), None);
        assert_eq!(e.on_request(None, ""), None);
    }

    #[test]
    fn the_placeholders_are_listed_for_info() {
        let e = expansion(Snapshot::default());
        let list = e.placeholders();
        assert!(list.contains(&"%server_time_<pattern>%".to_owned()));
        assert_eq!(list.len(), 15);
    }

    #[test]
    fn time_text_is_timeutil_get_time() {
        assert_eq!(time_text(0), "");
        assert_eq!(time_text(61), "1m 1s");
        assert_eq!(time_text(90_061), "1d 1h 1m 1s");
        assert_eq!(time_text(7200), "2h");
    }

    #[test]
    fn colored_tps_by_threshold() {
        assert_eq!(tps_text(20.0, true), "\u{a7}a20.00");
        assert_eq!(tps_text(17.0, true), "\u{a7}e17.00");
        assert_eq!(tps_text(15.0, true), "\u{a7}c15.00");
        assert_eq!(tps_text(25.0, false), "20.00");
    }

    #[test]
    fn uptime_tps_average_and_unique_joins() {
        let live: Live = Arc::new(Mutex::new(Snapshot::default()));
        let clock: Clock = Box::new(|| (NEW_YEAR + 3_723_000, 0));
        let e = ServerExpansion::new(live.clone(), clock);
        {
            let mut s = live.lock().unwrap();
            s.players = vec![PlayerSnap::new(1, "A"), PlayerSnap::new(2, "B")];
            s.tps = 20.0;
            s.observe(NEW_YEAR);
            s.tps = 10.0;
            s.observe(NEW_YEAR + 1000);
            s.players.truncate(1);
            s.observe(NEW_YEAR + 2000);
        }
        assert_eq!(e.on_request(None, "uptime").unwrap(), "1h 2m 3s");
        assert_eq!(e.on_request(None, "unique_joins").unwrap(), "2");
        assert_eq!(e.on_request(None, "tps_1").unwrap(), "13.33");
        assert_eq!(e.on_request(None, "tps_5_colored").unwrap(), "\u{a7}c13.33");
        assert_eq!(e.on_request(None, "tps_colored").unwrap(), "\u{a7}c10.00");
    }
}
