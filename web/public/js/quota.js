// Limite de SB'Music : 40 requêtes par 30 s. Les pages en laissent KEPT à la musique, et tout attend
// quand le serveur demande une pause (429). Mêmes règles que quota.rs (PC) et ApiQuota.kt (Android).

export const LIMIT = 40, KEPT = 8;
const WINDOW = 30_000;

export function quota(now = () => performance.now()) {
  let sent = [], pausedUntil = -Infinity;
  const q = {
    /** Prend une place : 0 si la requête peut partir, sinon le temps à attendre (ms) avant de redemander. */
    take(music) {
      const t = now();
      sent = sent.filter((x) => t - x < WINDOW);
      if (t < pausedUntil) return pausedUntil - t;
      if (!music && sent.length >= LIMIT - KEPT) return sent[sent.length - (LIMIT - KEPT)] + WINDOW - t;
      sent.push(t);
      return 0;
    },
    /** Une balise audio part sans attendre (notre serveur patiente pour elle), mais elle compte. */
    note() { sent.push(now()); },
    /** Le serveur a répondu 429. */
    refused(retryAfter) {
      pausedUntil = Math.max(pausedUntil, now() + Math.min(30, Math.max(1, Number(retryAfter) || 5)) * 1000);
    },
    /** Pour le compteur affiché : requêtes des 30 dernières secondes, et pause restante (ms). */
    used() {
      const t = now();
      return { count: sent.filter((x) => t - x < WINDOW).length, pause: Math.max(0, pausedUntil - t) };
    },
    async wait(music) {
      for (let ms; (ms = q.take(music)) > 0;) await new Promise((r) => setTimeout(r, ms));
    },
  };
  return q;
}
export const shared = quota();
