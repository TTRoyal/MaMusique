// Nouveautés de la version servie, écrites à la sortie par .github/notes.mjs.

/** Une entrée par version, la plus récente d'abord : `{ title, lines }`. */
export function versionNotes(text) {
  return text.split(/\n(?=### )/).map((block) => {
    const lines = block.split('\n').map((l) => l.trim()).filter(Boolean);
    const title = lines[0]?.startsWith('### ') ? lines.shift().slice(4) : '';
    return { title, lines: lines.map((l) => l.replace(/^• /, '')) };
  }).filter((v) => v.lines.length);
}

export const loadNotes = () => fetch('/notes.txt').then((r) => (r.ok ? r.text() : '')).then(versionNotes).catch(() => []);
