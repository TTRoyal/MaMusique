// Notes d'une release : une phrase courte par modification, rangée par appareil, puis celles des
// sorties précédentes du même canal. Les apps s'arrêtent à la version déjà installée : sauter
// plusieurs versions ne fait donc rien perdre.
//
// Une phrase s'écrit dans le corps d'un commit, une ligne par modification :
//   Note : phrase            (les trois appareils)
//   Note Android : phrase    (ou « Note PC », « Note Web », « Note PC et Android »)
// Un commit sans ligne « Note » est annoncé par son titre.
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import { pathToFileURL } from 'node:url';

const DIRS = { Android: 'app/', PC: 'pc/', Web: 'web/' };
const NAMES = Object.keys(DIRS);
/** Sorties précédentes gardées dans les notes. */
const HISTORY = 15;

/** « PC et Android » → ['Android', 'PC'] ; vide si le texte dit autre chose que des appareils. */
function devices(text) {
  const words = text.toLowerCase().replace(/^les trois( apps)?$/, 'android pc web').replace(/\bsite\b/g, 'web').split(/[\s,+/]+|\bet\b/).filter(Boolean);
  const known = words.map((w) => NAMES.find((n) => n.toLowerCase() === w));
  return known.includes(undefined) ? [] : NAMES.filter((n) => known.includes(n));
}

const sentence = (text) => {
  const t = text.replace(/\s*\(#\d+\)$/, '').trim().replace(/\.$/, '');
  return t.charAt(0).toUpperCase() + t.slice(1);
};

/** Phrases d'un commit, par appareil. */
export function commitNotes({ title, body = '', files = [] }) {
  const out = { Android: [], PC: [], Web: [] };
  const written = [...body.matchAll(/^[\s*•-]*Note(?: ([^:\n]*?))? ?: *(\S.*)$/gm)];
  for (const [, who, text] of written) for (const n of who ? devices(who) : NAMES) out[n].push(sentence(text));
  if (written.length) return out;

  const [, who, rest] = title.match(/^([^:]{2,30}?) ?: (.+)$/) || [];
  const named = who ? devices(who) : [];
  // Le serveur, la doc et les tests ne changent rien dans les apps.
  if (/^(serveur|docs?|tests?|ci)$/i.test(who || '')) return out;
  for (const n of NAMES) {
    const touched = files.some((f) => f.startsWith(DIRS[n]) && !f.startsWith('web/test/') && !f.endsWith('.md'));
    if (touched && (!named.length || named.includes(n))) out[n].push(sentence(named.length ? rest : title));
  }
  return out;
}

const section = (body, name) => {
  const lines = body.split(/\r?\n/);
  const start = lines.findIndex((l) => l.trim() === `## ${name}`);
  if (start < 0) return '';
  const end = lines.findIndex((l, i) => i > start && l.startsWith('## '));
  return lines.slice(start + 1, end < 0 ? undefined : end).join('\n').trim();
};

/** Texte complet : `previous` est la sortie d'avant, `{ build, body }`. */
export function releaseNotes(commits, previous) {
  const all = commits.map(commitNotes);
  return NAMES.map((name) => {
    const now = [...new Set(all.flatMap((c) => c[name]))].map((t) => `• ${t}`);
    const blocks = [now.join('\n') || `Rien de nouveau sur ${name === 'Web' ? 'le site' : name} dans cette version.`];
    const old = previous ? section(previous.body, name) : '';
    if (old) {
      blocks.push(...`### Version ${previous.build}\n${old}`.split(/\n(?=### )/).map((b) => b.trim())
        .filter((b) => b.includes('\n• ') && !b.includes('• Améliorations et corrections')).slice(0, HISTORY));
    }
    return `## ${name}\n${blocks.join('\n\n')}`;
  }).join('\n\n') + '\n';
}

function commitsIn(range) {
  const git = (...args) => execFileSync('git', args, { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 });
  return git('log', '--no-merges', '--format=%H', ...range).split('\n').filter(Boolean).map((sha) => ({
    title: git('show', '-s', '--format=%s', sha).trim(),
    body: git('show', '-s', '--format=%b', sha),
    files: git('-c', 'core.quotePath=false', 'show', '--format=', '--name-only', sha).split('\n').filter(Boolean),
  }));
}

// node .github/notes.mjs <releases.json> <prod|dev> <commit> > notes.md
if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [, , file, channel, sha] = process.argv;
  const tag = channel === 'prod' ? /^build-\d+$/ : /^beta-\d+$/;
  const last = JSON.parse(fs.readFileSync(file, 'utf8')).filter((r) => tag.test(r.tag_name))
    .map((r) => ({ build: Number(r.tag_name.split('-')[1]), body: r.body || '', commit: r.target_commitish }))
    .sort((a, b) => b.build - a.build)[0];
  let range = ['-1', sha];
  if (last) {
    try { execFileSync('git', ['cat-file', '-e', last.commit], { stdio: 'ignore' }); range = [`${last.commit}..${sha}`]; } catch { /* commit disparu */ }
  }
  process.stdout.write(releaseNotes(commitsIn(range), last));
}
