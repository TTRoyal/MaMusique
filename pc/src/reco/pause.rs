//! Pause des recommandations : ce que tu écoutes n'est pas noté, jusqu'au prochain 5 h du matin.
//! Mêmes règles que web/public/js/pause.js et SharedSettings.kt.

use chrono::{DateTime, Days, Local, NaiveTime, TimeZone, Timelike};

/// Réglage partagé : fin de la pause (ms), 0 quand il n'y en a pas.
pub const KEY: &str = "reco_pause_until";
/// Comme sur le serveur, une journée finit à 5 h. La pause s'enlève seule : oubliée, elle ferait
/// perdre des semaines d'écoutes.
const RESUME_HOUR: u32 = 5;

pub fn on() -> bool {
    crate::store::settings().get_f64(KEY).is_some_and(|until| until > super::log::now_ms() as f64)
}

pub fn set(pause: bool) {
    crate::shared::set(KEY, if pause { next_five() } else { 0 });
}

/// Prochain 5 h du matin (ms).
pub(super) fn next_five() -> i64 {
    resume_at(Local::now())
}

fn resume_at<Tz: TimeZone>(now: DateTime<Tz>) -> i64 {
    let day = now.date_naive() + Days::new(u64::from(now.hour() >= RESUME_HOUR));
    let at = day.and_time(NaiveTime::from_hms_opt(RESUME_HOUR, 0, 0).unwrap_or_default());
    now.timezone().from_local_datetime(&at).earliest().map_or(0, |t| t.timestamp_millis())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    // Mêmes cas que web/test/pause.test.mjs.
    #[test]
    fn resumes_at_five() {
        let at = |s: &str| DateTime::<FixedOffset>::parse_from_rfc3339(s).unwrap();
        for (now, end) in [
            ("2026-12-27T01:28:00+01:00", "2026-12-27T05:00:00+01:00"),
            ("2026-12-27T05:00:00+01:00", "2026-12-28T05:00:00+01:00"),
            ("2026-12-31T21:00:00+01:00", "2027-01-01T05:00:00+01:00"),
        ] {
            assert_eq!(resume_at(at(now)), at(end).timestamp_millis());
        }
    }
}
