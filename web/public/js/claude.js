// Rubrique « Claude » des réglages : l'adresse à donner à Claude, ou l'état de la connexion et ses dernières
// actions (claude-auth.mjs, même adresse). Mêmes textes que claude.rs (PC) et ClaudeSettings.kt (Android).
import * as auth from './auth.js';
import { fail, html, icon, toast } from './ui.js';

const URL_MCP = 'https://mamusique-web.dev.tweastly.com/mcp';
const CONNECTORS = 'https://claude.ai/customize/connectors';
const GLYPHS = { play: 'play', list: 'queue', heart: 'heartO', tune: 'tune' };

async function ask(method = 'GET') {
  const res = await fetch('/claude/status', { method, headers: { Authorization: `Bearer ${await auth.token()}` } });
  if (!res.ok) throw new Error((await res.json().catch(() => ({}))).error || `Erreur ${res.status}`);
  return res.json();
}
/** L'état, ou `{ failed: true }`. */
export const load = () => ask().catch(() => ({ failed: true }));

/** L'heure aujourd'hui, sinon le jour. */
export function when(at, now = new Date()) {
  const d = new Date(at);
  return d.toDateString() === now.toDateString() ? d.toLocaleTimeString('fr-FR', { hour: '2-digit', minute: '2-digit' }) : d.toLocaleDateString('fr-FR', { day: 'numeric', month: 'short' });
}

export function view(s) {
  if (!s) return html`<p class="hint">Vérification…</p>`;
  if (s.failed) return html`<p class="hint">L’état de la connexion n’a pas pu être lu.</p><button class="soft" data-do="claude-again">${icon('sync')}Réessayer</button>`;
  if (s.connected) {
    return html`<div class="uptodate"><i>${icon('check')}</i><span class="grow">Claude est connecté<small>À ton compte SB’Music</small></span><button class="soft" data-do="claude-off">Déconnecter</button></div>
      ${s.actions.length > 0 && html`<h4 class="did">Ses dernières actions</h4><ul class="did">${s.actions.map((a) => html`<li>${icon(GLYPHS[a.kind] || 'check')}<span>${a.text}</span><small>${when(a.at)}</small></li>`)}</ul>`}`;
  }
  return html`<p class="hint">Demande à Claude de chercher, de lancer un titre ou de créer une playlist.</p>
    <ol class="steps"><li><div>Copie l’adresse de MaMusique.<span class="copy"><span>${URL_MCP.slice(8)}</span><button class="soft" data-do="claude-copy">${icon('copy')}Copier</button></span></div></li>
      <li><div>Dans Claude, sur ordinateur, ouvre Connecteurs, puis ajoute un connecteur personnalisé avec cette adresse.</div></li><li><div>Appuie sur Autoriser.</div></li></ol>
    <button class="soft open" data-do="claude-open">${icon('share')}Ouvrir Claude</button>`;
}

/** Rend le nouvel état, s'il a changé. */
export async function act(what, button) {
  if (what === 'claude-copy') {
    try { await navigator.clipboard.writeText(URL_MCP); toast('Adresse copiée'); } catch { toast(URL_MCP); }
  }
  if (what === 'claude-open') open(CONNECTORS, '_blank', 'noopener');
  if (what === 'claude-again') { button.disabled = true; return load(); }
  if (what === 'claude-off') {
    button.disabled = true;
    try { return await ask('DELETE'); } catch (e) { button.disabled = false; fail(e, 'Claude n’a pas pu être déconnecté.'); }
  }
}
