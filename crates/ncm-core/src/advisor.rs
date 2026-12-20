//! The database checks of Nextcloud's own "Serverinfo" app, put in order:
//! which of their results mean something and which appear on every server
//! that is used.
//!
//! The values are calculated as Nextcloud does it, from the counters
//! MariaDB keeps since its start.

use std::collections::BTreeMap;

use ncm_api::{DatabaseAdvice, DatabaseInfo, DatabaseVerdict};

/// The counters that are read (`SHOW GLOBAL STATUS`).
pub const COUNTERS: [&str; 7] =
    ["Questions", "Slow_queries", "Uptime", "Sort_rows", "Handler_read_first", "Handler_read_rnd", "Handler_read_rnd_next"];

/// Nextcloud's name of the check for slow queries.
pub const SLOW: &str = "Slow_query_ratio";
/// Percent of slow queries from which Nextcloud reports a failure.
pub const SLOW_PERCENT: f64 = 0.05;
/// Queries needed before a share of them says anything.
const ENOUGH: u64 = 5000;

/// Nextcloud's check, its counter, the value per hour from which it
/// reports, and the one per second that is a lot for a NAS.
const RATES: [(&str, &str, f64, f64); 4] = [
    ("Sort_rows", "Sort_rows", 60.0, 10_000.0),
    ("Handler_read_first_rate", "Handler_read_first", 1.0, 100.0),
    ("Handler_read_rnd_rate", "Handler_read_rnd", 1.0, 10_000.0),
    ("Handler_read_rnd_next_rate", "Handler_read_rnd_next", 1.0, 50_000.0),
];

type Counters = BTreeMap<String, u64>;

fn get(c: &Counters, key: &str) -> u64 {
    c.get(key).copied().unwrap_or(0)
}

fn share(slow: u64, all: u64) -> f64 {
    #[expect(clippy::cast_precision_loss, reason = "a share to show")]
    if all == 0 { 0.0 } else { slow as f64 / all as f64 * 100.0 }
}

/// MariaDB counts every query without an index as slow, however fast it
/// was, and does so with the slow query log switched off as well.
pub fn counts_unindexed(db: &DatabaseInfo) -> bool {
    db.variables.get("log_queries_not_using_indexes").is_some_and(|v| v == "ON")
}

/// Started again or set back since `old`.
fn begun_anew(old: &Counters, now: &Counters) -> bool {
    ["Uptime", "Questions", "Slow_queries"].iter().any(|k| get(now, k) < get(old, k))
}

/// Where to count from, so that what was counted while every query without
/// an index was slow is left out.
fn counted_from(db: &DatabaseInfo, before: Option<&DatabaseInfo>) -> Counters {
    let Some(old) = before.filter(|b| !b.counters.is_empty()) else { return db.counters.clone() };
    if begun_anew(&old.counters, &db.counters) {
        // Everything since the start was counted with the settings of now.
        return Counters::from([("Questions".into(), 0), ("Slow_queries".into(), 0)]);
    }
    if counts_unindexed(old) {
        return db.counters.clone();
    }
    if old.counted_from.is_empty() { old.counters.clone() } else { old.counted_from.clone() }
}

/// Fills in what Nextcloud reports about this database and what it means.
/// `before` is the last check.
pub fn judge(db: &mut DatabaseInfo, before: Option<&DatabaseInfo>) {
    db.advice.clear();
    db.counted_from.clear();
    if db.counters.is_empty() {
        return;
    }
    if !counts_unindexed(db) {
        db.counted_from = counted_from(db, before);
    }
    let percent = share(get(&db.counters, "Slow_queries"), get(&db.counters, "Questions"));
    if percent > SLOW_PERCENT {
        let asked = get(&db.counters, "Questions").saturating_sub(get(&db.counted_from, "Questions"));
        let slow = get(&db.counters, "Slow_queries").saturating_sub(get(&db.counted_from, "Slow_queries"));
        let verdict = if counts_unindexed(db) {
            DatabaseVerdict::Unindexed
        } else if asked < ENOUGH {
            DatabaseVerdict::Waiting
        } else if share(slow, asked) > SLOW_PERCENT {
            DatabaseVerdict::Slow
        } else {
            DatabaseVerdict::Earlier
        };
        db.advice.push(DatabaseAdvice { id: SLOW.into(), value: percent, verdict });
    }
    let uptime = get(&db.counters, "Uptime");
    if uptime == 0 {
        return;
    }
    for (id, counter, from, much) in RATES {
        #[expect(clippy::cast_precision_loss, reason = "a rate to show")]
        let second = get(&db.counters, counter) as f64 / uptime as f64;
        let hour = second * 3600.0;
        if hour > from {
            let verdict = if second < much { DatabaseVerdict::Harmless } else { DatabaseVerdict::High };
            db.advice.push(DatabaseAdvice { id: id.into(), value: hour, verdict });
        }
    }
}

/// What was found out about slow queries, if Nextcloud reports them.
pub fn slow(db: &DatabaseInfo) -> Option<&DatabaseAdvice> {
    db.advice.iter().find(|a| a.id == SLOW)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db(unindexed: bool, questions: u64, slow: u64, uptime: u64) -> DatabaseInfo {
        DatabaseInfo {
            kind: "mysql".into(),
            variables: [("log_queries_not_using_indexes".to_string(), if unindexed { "ON" } else { "OFF" }.to_string())].into(),
            counters: [("Questions", questions), ("Slow_queries", slow), ("Uptime", uptime)].map(|(k, v)| (k.to_string(), v)).into(),
            ..DatabaseInfo::default()
        }
    }

    fn after(mut now: DatabaseInfo, before: &DatabaseInfo) -> (DatabaseInfo, Option<DatabaseVerdict>) {
        judge(&mut now, Some(before));
        let v = slow(&now).map(|a| a.verdict);
        (now, v)
    }

    #[test]
    fn the_numbers_nextcloud_shows() {
        let mut d = db(true, 315_866, 21_261, 170_000);
        d.counters
            .extend([("Sort_rows", 357_472), ("Handler_read_first", 5194), ("Handler_read_rnd", 273_842)].map(|(k, v)| (k.into(), v)));
        d.counters.insert("Handler_read_rnd_next".into(), 7_492_845);
        judge(&mut d, None);
        let shown: Vec<(&str, i64, DatabaseVerdict)> =
            d.advice.iter().map(|a| (a.id.as_str(), (a.value * 1000.0).round() as i64, a.verdict)).collect();
        assert_eq!(shown[0], (SLOW, 6731, DatabaseVerdict::Unindexed));
        assert_eq!(shown.len(), 5);
        assert!(shown[1..].iter().all(|(_, _, v)| *v == DatabaseVerdict::Harmless), "{shown:?}");
        assert_eq!(shown[4].1 / 1000, 158_672);
        // A lot for a NAS is said to be a lot.
        d.counters.insert("Handler_read_rnd_next".into(), 170_000 * 60_000);
        judge(&mut d, None);
        assert_eq!(d.advice[4].verdict, DatabaseVerdict::High);
    }

    #[test]
    fn old_counts_are_told_from_slow_queries() {
        // Switched off without a restart: the next check starts to count.
        let on = db(true, 300_000, 20_000, 1000);
        let (first, v) = after(db(false, 301_000, 20_050, 2000), &on);
        assert_eq!(v, Some(DatabaseVerdict::Waiting));
        let (second, v) = after(db(false, 302_000, 20_050, 3000), &first);
        assert_eq!(v, Some(DatabaseVerdict::Waiting), "too few queries");
        assert_eq!(second.counted_from, first.counters);
        // Counted over several checks, not only since the last one.
        let (third, v) = after(db(false, 307_000, 20_051, 4000), &second);
        assert_eq!(v, Some(DatabaseVerdict::Earlier));
        let (_, v) = after(db(false, 317_000, 20_500, 5000), &third);
        assert_eq!(v, Some(DatabaseVerdict::Slow));
        // Switched on again: that is the reason.
        assert_eq!(after(db(true, 318_000, 20_900, 6000), &third).1, Some(DatabaseVerdict::Unindexed));
    }

    #[test]
    fn a_restart_counts_from_zero() {
        let on = db(true, 300_000, 20_000, 1000);
        assert_eq!(after(db(false, 4000, 0, 60), &on).1, None);
        assert_eq!(after(db(false, 4000, 40, 60), &on).1, Some(DatabaseVerdict::Waiting));
        let (now, v) = after(db(false, 9000, 40, 600), &on);
        assert_eq!(v, Some(DatabaseVerdict::Slow));
        // It stays so at the next check.
        assert_eq!(after(db(false, 9100, 40, 700), &now).1, Some(DatabaseVerdict::Slow));
    }

    #[test]
    fn nothing_without_counters() {
        let mut d = DatabaseInfo { kind: "pgsql".into(), ..DatabaseInfo::default() };
        judge(&mut d, None);
        assert!(d.advice.is_empty() && slow(&d).is_none());
        let mut idle = db(false, 0, 0, 0);
        judge(&mut idle, None);
        assert!(idle.advice.is_empty());
    }
}
