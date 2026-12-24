// Minuteur de sommeil : règles communes aux trois apps. Mêmes règles que pc/src/player/sleep.rs et
// player/Sleep.kt : les modifier ensemble. Il suit la musique (playback.js) : réglé d'un appareil, il
// arrête celui d'où sort le son. En mémoire : { until } (ms, horloge d'ici) ou { end: true } (fin du titre).

/** Durées proposées, en minutes. */
export const CHOICES = [15, 30, 60];
/** Le son baisse pendant les dernières secondes : avant l'heure prévue, et avant la fin du titre. */
export const FADE = 30, FADE_END = 10;

export const after = (minutes, now = Date.now()) => ({ until: now + minutes * 60_000 });
/** Tel qu'il circule entre les appareils : le temps qui reste, car leurs horloges diffèrent. */
export const write = (s, now = Date.now()) => (s?.end ? { end: true } : s?.until > now ? { left: (s.until - now) / 1000 } : null);
/** Reçu il y a `age` ms ; null s'il n'y en a pas, ou plus. */
export function read(v, age = 0, now = Date.now()) {
  if (v?.end === true) return { end: true };
  const until = now - age + Number(v?.left) * 1000;
  return until > now ? { until } : null;
}
/** Volume à appliquer (0 à 1). `rest` : ce qu'il reste du titre (s), null si on ne sait pas. */
export function level(s, rest, now = Date.now()) {
  if (!s || (s.end && rest === null)) return 1;
  const x = Math.min(1, Math.max(0, s.end ? rest / FADE_END : (s.until - now) / 1000 / FADE));
  return x * x;
}
/** « 12 min », « Fin » : à côté de la lune. */
export const short = (s, now = Date.now()) => (!s ? '' : s.end ? 'Fin' : `${Math.max(1, Math.ceil((s.until - now) / 60_000))} min`);
