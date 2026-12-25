//! Limite de SB'Music : 40 requêtes par 30 s. Les pages en laissent `KEPT` à la musique, et tout
//! attend quand le serveur demande une pause (429). Mêmes règles que ApiQuota.kt et quota.js.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const LIMIT: usize = 40;
pub const KEPT: usize = 8;
const WINDOW: Duration = Duration::from_secs(30);

#[derive(Default)]
struct Inner {
    sent: VecDeque<Instant>,
    paused_until: Option<Instant>,
}

#[derive(Default)]
pub struct Quota(Mutex<Inner>);

impl Quota {
    /// Prend une place, ou dit combien de temps attendre avant de redemander.
    fn take(&self, music: bool, now: Instant) -> Result<(), Duration> {
        let mut q = self.0.lock().unwrap();
        while q.sent.front().is_some_and(|t| now.duration_since(*t) >= WINDOW) {
            q.sent.pop_front();
        }
        if let Some(until) = q.paused_until.filter(|t| *t > now) {
            return Err(until - now);
        }
        if !music && q.sent.len() >= LIMIT - KEPT {
            return Err(q.sent[q.sent.len() - (LIMIT - KEPT)] + WINDOW - now);
        }
        q.sent.push_back(now);
        Ok(())
    }

    /// Pour le compteur affiché : requêtes des 30 dernières secondes, et pause restante.
    pub fn used(&self) -> (usize, Duration) {
        self.used_at(Instant::now())
    }

    fn used_at(&self, now: Instant) -> (usize, Duration) {
        let q = self.0.lock().unwrap();
        let count = q.sent.iter().filter(|t| now.duration_since(**t) < WINDOW).count();
        (count, q.paused_until.map_or(Duration::ZERO, |t| t.saturating_duration_since(now)))
    }

    /// Places libres tout de suite pour une page : une page faite de plusieurs recherches s'y adapte
    /// au lieu d'attendre.
    pub fn free(&self) -> usize {
        self.free_at(Instant::now())
    }

    fn free_at(&self, now: Instant) -> usize {
        let q = self.0.lock().unwrap();
        if q.paused_until.is_some_and(|t| t > now) {
            return 0;
        }
        (LIMIT - KEPT).saturating_sub(q.sent.iter().filter(|t| now.duration_since(**t) < WINDOW).count())
    }

    /// Attend son tour. Faux si la requête n'est plus voulue.
    pub fn wait(&self, music: bool, wanted: &dyn Fn() -> bool) -> bool {
        loop {
            if !wanted() {
                return false;
            }
            match self.take(music, Instant::now()) {
                Ok(()) => return true,
                Err(d) => std::thread::sleep(d.min(Duration::from_millis(100))),
            }
        }
    }

    /// Le serveur a répondu 429.
    pub fn refused(&self, retry_after: Option<u64>) {
        self.refused_at(retry_after, Instant::now());
    }

    fn refused_at(&self, retry_after: Option<u64>, now: Instant) {
        let until = now + Duration::from_secs(retry_after.unwrap_or(5).clamp(1, 30));
        let mut q = self.0.lock().unwrap();
        q.paused_until = q.paused_until.max(Some(until));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_room_for_the_music() {
        let (q, t) = (Quota::default(), Instant::now());
        let s = Duration::from_secs;
        for i in 0..32 {
            assert_eq!(q.take(false, t + Duration::from_millis(i * 100)), Ok(()));
        }
        assert_eq!((q.free_at(t + s(10)), q.free_at(t + s(31))), (0, 11));
        assert_eq!(q.take(false, t + s(10)), Err(s(20)));
        assert_eq!(q.take(true, t + s(10)), Ok(()));
        // La musique a pris une place : il faut attendre la sortie des deux premières.
        assert_eq!(q.take(false, t + s(30)), Err(Duration::from_millis(100)));
        assert_eq!(q.take(false, t + s(34)), Ok(()));
    }

    #[test]
    fn counts_the_last_thirty_seconds() {
        let (q, t) = (Quota::default(), Instant::now());
        let s = Duration::from_secs;
        let _ = q.take(false, t);
        let _ = q.take(true, t + s(10));
        assert_eq!(q.used_at(t + s(20)), (2, s(0)));
        assert_eq!(q.used_at(t + s(30)), (1, s(0)));
        q.refused_at(Some(8), t + s(30));
        assert_eq!(q.used_at(t + s(32)), (1, s(6)));
        assert_eq!(q.used_at(t + s(41)), (0, s(0)));
    }

    #[test]
    fn everything_waits_after_a_refusal() {
        let (q, t) = (Quota::default(), Instant::now());
        let s = Duration::from_secs;
        q.refused_at(Some(12), t);
        q.refused_at(None, t); // plus court : ne raccourcit pas la pause
        assert_eq!((q.free_at(t + s(2)), q.free_at(t + s(12))), (0, 32));
        assert_eq!(q.take(true, t + s(2)), Err(s(10)));
        assert_eq!(q.take(true, t + s(12)), Ok(()));
        q.refused_at(Some(600), t);
        assert_eq!(q.take(true, t + s(20)), Err(s(10)));
    }
}
