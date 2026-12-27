// Pannes de SB'Music, du serveur MaMusique ou du site. Les appels qui échouent les signalent, mais c'est
// une vérification qui décide, deux fois de suite : une coupure d'une seconde n'affiche rien.
// Mêmes règles que outage.rs (PC) et Outage.kt (Android).

export const AGAIN = 30_000, CONFIRM = 3_000, CALM = 10_000;
const WHAT = ['sb', 'ma', 'site'];
const pause = (ms) => new Promise((r) => setTimeout(r, ms));

/** `probe` rend, pour `net` (la connexion), `sb`, `ma` et `site` : 'ok', 'ko' ou 'un' (pas vérifiable), et `closed` : le message de SB'Music s'il est fermé au public. */
export function watcher(probe, { now = () => performance.now(), wait = pause, later = setTimeout, cancel = clearTimeout } = {}) {
  const listeners = new Set();
  let running = null, checked = -Infinity, timer = 0;
  const o = {
    state: { net: 'ok', sb: 'ok', ma: 'ok', site: 'ok' },
    trying: false, failed: false, hidden: false, next: 0,
    isDown: (what) => o.state[what] === 'ko',
    any: () => WHAT.some(o.isDown),
    /** Secondes avant le prochain essai. */
    left: () => Math.max(0, Math.ceil((o.next - now()) / 1000)),
    /** `fn(back)` : `back` liste ce qui vient de remarcher. */
    onChange: (fn) => listeners.add(fn),
    /** Un appel a échoué : à vérifier, un peu plus tard si on vient de le faire. En panne, un essai est déjà prévu. */
    report() {
      if (running) return running;
      if (o.any()) return Promise.resolve();
      const rest = CALM - (now() - checked);
      if (rest <= 0) return o.check();
      cancel(timer);
      timer = later(o.check, rest);
      return Promise.resolve();
    },
    /** Attend la fin de la vérification en cours, s'il y en a une. */
    settled: () => running || Promise.resolve(),
    check() { return running ??= run().finally(() => { running = null; }); },
  };
  const tell = (back = []) => listeners.forEach((fn) => fn(back));
  /** Sans connexion, rien ne dit que les serveurs sont en panne. */
  const look = async () => { const s = await probe(); return s.net === 'ko' ? { ...s, sb: 'un', ma: 'un', site: 'un' } : s; };
  async function run() {
    cancel(timer);
    const before = { ...o.state };
    o.trying = true;
    if (o.any()) tell();
    let s = await look();
    if (WHAT.some((w) => s[w] === 'ko' && before[w] !== 'ko')) { await wait(CONFIRM); s = await look(); }
    const back = WHAT.filter((w) => before[w] === 'ko' && s[w] !== 'ko');
    o.failed = WHAT.some((w) => before[w] === 'ko' && s[w] === 'ko');
    Object.assign(o, { state: s, trying: false });
    checked = now();
    if (o.any()) { o.next = now() + AGAIN; timer = later(o.check, AGAIN); } else o.hidden = false;
    tell(back);
  }
  return o;
}

/** Réponse d'un serveur qui n'arrive pas à répondre. Une erreur 500 isolée n'est pas une panne. */
export const isOutage = (status) => [0, 502, 503, 504].includes(status) || (status >= 520 && status <= 524);

const ask = (path, headers) => fetch(path, { cache: 'no-store', headers, signal: AbortSignal.timeout(10_000) });
/** Le message de SB'Music quand il est fermé au public (`{"closed":true,"message":…}`), sinon rien. */
export function closedMessage(text) {
  try {
    const v = JSON.parse(text);
    return v?.closed === true ? (typeof v.message === 'string' && v.message.trim().slice(0, 300)) || 'SB’Music est fermé au public.' : undefined;
  } catch { return undefined; }
}

/** Jeton du compte, donné par auth.js. */
export const account = { token: async () => null };
/** SB'Music marche, est en panne, ou est `closed`. Fermé au public, il reste ouvert aux comptes débloqués par un code. */
export async function lookSb(get, token) {
  // Sans jeton, un serveur en état de marche répond « non connecté ».
  let r = await get();
  if (isOutage(r.status) && closedMessage(r.text)) {
    const mine = await token();
    if (mine) r = await get(mine);
  }
  return isOutage(r.status) ? { sb: 'ko', closed: closedMessage(r.text) } : { sb: 'ok' };
}

/** Une image se demande à un autre site sans rien lui envoyer d'autre. */
const seen = (src) => new Promise((done) => {
  const img = new Image();
  const end = (v) => { clearTimeout(t); img.onload = img.onerror = null; done(v); };
  const t = setTimeout(end, 8000, false);
  img.referrerPolicy = 'no-referrer';
  img.onload = () => end(true);
  img.onerror = () => end(false);
  img.src = `${src}?${Date.now()}`;
});

async function probe() {
  const none = { net: 'ko', sb: 'un', ma: 'un', site: 'un' };
  if (!navigator.onLine) return none;
  if ((await ask('/health').then((r) => r.text(), () => '')) !== 'ok') {
    // Le site muet, on ne sait plus rien : d'autres adresses disent si la connexion marche.
    const [net, sb] = await Promise.all([seen('https://www.deezer.com/favicon.ico'), seen('https://sb-music.com/favicon.ico')]);
    return net || sb ? { net: 'ok', sb: sb ? 'ok' : 'un', ma: 'un', site: 'ko' } : none;
  }
  const status = (path) => ask(path).then((r) => { r.body?.cancel(); return r.status; }, () => 0);
  const me = (token) => ask('/sb/api/me', token && { Authorization: `Bearer ${token}` }).then(async (r) => ({ status: r.status, text: await r.text() })).catch(() => ({ status: 0 }));
  const [sb, ma] = await Promise.all([lookSb(me, () => account.token().catch(() => null)), status('/v1/bilan/home')]);
  return { net: 'ok', site: 'ok', ...sb, ma: isOutage(ma) || ma === 404 ? 'ko' : 'ok' };
}

export const outage = watcher(probe);
