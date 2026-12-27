// Pages de panne. Mêmes textes et mêmes mesures que pc/src/ui/outage.rs et ui/screens/OutageScreen.kt.
import { outage } from './outage.js';
import { $, html, icon, wide } from './ui.js';

const LAYERS = [[64, 7, 'var(--c1)', 0.75, 0.2], [96, 10, 'var(--c2)', 0.45, 0.55], [140, 8, 'var(--text)', 0.3, 0.1]];
const smooth = (t) => { const c = Math.min(1, Math.max(0, t)); return c * c * (3 - 2 * c); };
/** La vague du lecteur, qui retombe à plat là où la musique s'arrête. Calée à droite : la gauche se coupe. */
function wave() {
  const [h, k, fade] = wide() ? [190, 3.6, 380] : [128, 2.1, 133];
  const w = 1600, base = h - 14;
  const path = ([l, a, color, alpha, shift]) => {
    let d = `M0 ${base}`;
    for (let x = 0; x <= w; x += 4) {
      const u = ((((x - w) / (l * k) + shift) % 1) + 1) % 1;
      d += `L${x} ${(base - 12 * a * k * u * (1 - u) * smooth((w - x) / fade)).toFixed(1)}`;
    }
    return html`<path d="${d}V${base}Z" style="fill:${color}" opacity="${alpha}"/>`;
  };
  return html`<div class="o-wave" aria-hidden="true"><span><svg width="${w}" height="${h}" viewBox="0 0 ${w} ${h}">${LAYERS.map(path)}</svg></span><i></i></div>`;
}

const SAYS = { ok: ['M5 12.5l4.5 4.5L19 7.5', 'Répond'], ko: ['M6 6l12 12M18 6L6 18', 'En panne'], un: ['M6 12h12', 'Pas vérifiable'] };
function rows() {
  const { net, sb, ma, site, closed } = outage.state;
  const list = [['Ta connexion', net], ['Serveur MaMusique', site === 'ko' ? 'ko' : ma], ['SB’Music', sb, closed && 'Fermé']];
  return html`<ul class="o-rows" aria-label="Ce qui répond">${list.map(([name, s, word]) => html`<li data-is="${s}"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="${SAYS[s][0]}"/></svg><b>${name}</b><small>${word || SAYS[s][1]}</small></li>`)}</ul>`;
}

const PAGES = {
  sb: ['SB’Music ne répond pas', 'La panne vient de chez eux, pas de ta connexion. Tes titres reviendront tout seuls dès que SB’Music remarchera.', () => html`<a href="#/radios">${wide() ? 'Écouter la radio' : 'Radios'}</a>`],
  closed: ['SB’Music est fermé au public', 'Si un administrateur de SB’Music t’a donné un code d’accès, entre-le sur leur site. Ta musique reviendra ensuite ici toute seule.', () => html`<a href="https://sb-music.com" target="_blank" rel="noreferrer">Ouvrir SB’Music</a>`],
  party: ['Pas de soirée pour l’instant', 'Le serveur MaMusique ne répond pas, et les invités passent par lui. Le reste de ta musique marche normalement.', () => html`<a href="#/">${wide() ? 'Retour à l’accueil' : 'Accueil'}</a>`],
  site: ['Le serveur de MaMusique ne répond pas', 'Le site a besoin de lui pour lire ta musique. Sur les applis PC et Android, elle marche toujours.', () => html`<a href="https://dev.tweastly.com" target="_blank" rel="noreferrer">Ouvrir DevHub</a>`],
};
/** `corner` : la pastille du compte, sur téléphone (sur grand écran, elle est dans la barre du haut). */
export function outagePage(what, corner) {
  const closed = what === 'sb' && outage.state.closed;
  const [title, text, second] = PAGES[closed ? 'closed' : what];
  return html`<section class="outage ${what !== 'sb' && 'amber'}">${corner}${wave()}<div class="o-body"><div class="o-text"><h1>${title}</h1>${closed && html`<p>« ${closed} »</p>`}<p>${text}</p>
    <div class="o-do"><button data-act="again"></button>${second()}</div><p class="o-next" role="status"></p></div>${rows()}</div></section>`;
}

/** Les applis et le site marchent sans le serveur MaMusique : un simple bandeau sur l'accueil. */
export const notice = () => outage.isDown('ma') && !outage.isDown('sb') && !outage.hidden && html`<div class="outnote" role="status"><i></i><p><b>Le serveur MaMusique ne répond pas.</b> ${wide()
  ? 'Ta musique marche normalement. Les soirées et la synchro entre appareils reprendront à son retour.' : 'Ta musique marche, mais pas les soirées ni la synchro.'}</p><button class="ib" data-act="hidenote" aria-label="Masquer ce message">${icon('close')}</button></div>`;

/** Bouton et compte à rebours, sans redessiner la page. */
export function tick() {
  const { trying, failed } = outage;
  const put = (el, text) => { if (el.textContent !== text) el.textContent = text; };
  for (const el of document.querySelectorAll('.outage')) {
    const b = $('[data-act="again"]', el), soon = $('.o-next', el);
    put(b, trying ? 'Essai…' : 'Réessayer');
    b.disabled = trying;
    // Un lecteur d'écran n'annonce que le début et la fin d'un essai, pas chaque seconde.
    soon.setAttribute('aria-live', trying || outage.left() >= 30 ? 'polite' : 'off');
    put(soon, trying ? 'On vérifie…' : `${failed ? (outage.state.closed ? 'Toujours fermé. ' : 'Toujours rien. ') : ''}Nouvel essai dans ${outage.left()} s`);
  }
}

/** Le site lui-même ne répond plus : page entière, mais jamais par-dessus une musique qui joue encore. */
export function cover(playing) {
  let el = $('#outage');
  if (!outage.isDown('site') || (playing && !el)) return el?.remove();
  if (!el) {
    el = Object.assign(document.createElement('div'), { id: 'outage' });
    el.addEventListener('click', (e) => { if (e.target.closest('[data-act="again"]')) outage.check(); });
    document.body.append(el);
  }
  const text = String(html`<a class="logo" href="#/"><img src="/icons/logo.svg" alt=""><span>MaMusique</span></a>${outagePage('site')}`);
  if (el.old !== text) { el.old = text; el.innerHTML = text; }
}
