// Stockage : réglages dans localStorage, journal et jetons dans IndexedDB.

const PREFIX = 'mm:';

export const settings = {
  get(key, fallback = null) {
    try {
      const v = localStorage.getItem(PREFIX + key);
      return v === null ? fallback : JSON.parse(v);
    } catch { return fallback; }
  },
  set(key, value) {
    try {
      if (value === null || value === undefined) localStorage.removeItem(PREFIX + key);
      else localStorage.setItem(PREFIX + key, JSON.stringify(value));
    } catch (e) { console.warn('réglage non enregistré', key, e); }
  },
};

let opening;
function open() {
  return opening ??= new Promise((resolve, reject) => {
    const req = indexedDB.open('mamusique', 1);
    req.onupgradeneeded = () => {
      req.result.createObjectStore('kv');
      req.result.createObjectStore('events', { keyPath: 'uid' });
      req.result.createObjectStore('outbox', { autoIncrement: true });
    };
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => { opening = null; reject(req.error); };
  });
}

/** Une transaction : `fn` reçoit les magasins et rend une requête, dont le résultat est rendu. */
export async function tx(names, mode, fn) {
  const db = await open();
  return new Promise((resolve, reject) => {
    const t = db.transaction(names, mode);
    const req = fn(...[names].flat().map((n) => t.objectStore(n)));
    t.oncomplete = () => resolve(req?.result);
    t.onerror = t.onabort = () => reject(t.error);
  });
}

export const kv = {
  get: (key) => tx('kv', 'readonly', (s) => s.get(key)),
  set: (key, value) => tx('kv', 'readwrite', (s) => (value === null ? s.delete(key) : s.put(value, key))),
};
