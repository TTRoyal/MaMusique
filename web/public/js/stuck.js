// La lecture est demandée mais plus rien n'avance : en sortie de veille, le navigateur garde parfois un
// son figé, ou un chargement sans fin, sans signaler d'erreur. Comme player/output.rs sur PC.

/** Sans rien de neuf, en secondes : son figé, chargement, reconnexion d'une radio (qui attend jusqu'à 30 s). */
const PATIENCE = { sound: 8, loading: 25, radio: 45 };
const MAX_TRIES = 4;

/**
 * À appeler chaque seconde. `sign` change dès que la lecture ou le chargement avance ; `heard` : la
 * lecture elle-même. Compte les appels et non l'heure : la veille ne compte pas. Rend « again »
 * (relancer), « stop » (rien n'y fait) ou null.
 */
export function watcher() {
  let last = null, heardAt = null, still = 0, tries = 0;
  return ({ playing, loading, radio, heard, sign }) => {
    if (!playing) { last = null; still = tries = 0; return null; }
    if (heardAt !== null && heard > heardAt && !loading) tries = 0;
    heardAt = heard;
    if (sign !== last) { last = sign; still = 0; return null; }
    if (++still < PATIENCE[!loading ? 'sound' : radio ? 'radio' : 'loading']) return null;
    still = 0;
    if (tries++ < MAX_TRIES) return 'again';
    tries = 0;
    return 'stop';
  };
}
