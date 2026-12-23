// Fabrique les fichiers tirés de paquets npm : police, icônes de l'interface, icônes de l'app.
// À relancer seulement si la liste ci-dessous change : le résultat est dans le dépôt.
import fs from 'node:fs';
import sharp from 'sharp';

const pub = new URL('../public/', import.meta.url);
const mod = new URL('../node_modules/', import.meta.url);

const ICONS = {
  home: 'round/home', search: 'round/search', library: 'round/library_music', note: 'round/music_note',
  play: 'round/play_arrow', pause: 'round/pause', next: 'round/skip_next', prev: 'round/skip_previous',
  shuffle: 'round/shuffle', repeat: 'round/repeat', repeatOne: 'round/repeat_one',
  heart: 'round/favorite', heartO: 'round/favorite_border', down: 'round/thumb_down', downO: 'outlined/thumb_down',
  more: 'round/more_vert', add: 'round/add', check: 'round/check', close: 'round/close',
  back: 'round/arrow_back', forward: 'round/arrow_forward', collapse: 'round/keyboard_arrow_down',
  queue: 'round/queue_music', playlistAdd: 'round/playlist_add', history: 'round/history', album: 'round/album',
  person: 'round/person', remove: 'round/remove_circle_outline', volume: 'round/volume_up', mute: 'round/volume_off',
  lyrics: 'round/lyrics',
  star: 'round/auto_awesome', edit: 'round/edit', trash: 'round/delete_outline', up: 'round/keyboard_arrow_up',
  route: 'round/directions_car', eclair: 'round/bolt', lune: 'round/nightlight_round', soleil: 'round/wb_sunny',
  sport: 'round/fitness_center', casque: 'round/headphones',
  party: 'round/groups', qr: 'round/qr_code_2', link: 'round/link', share: 'round/share', grip: 'round/drag_indicator', tv: 'round/fullscreen', tvOff: 'round/fullscreen_exit',
  devices: 'round/devices', phone: 'round/smartphone', computer: 'round/computer', web: 'round/public',
  radio: 'round/radio', podcast: 'round/podcasts',
};

const svg = (name) => fs.readFileSync(new URL(`@material-design-icons/svg/${name}.svg`, mod), 'utf8')
  .replace(/^[\s\S]*?<svg[^>]*>/, '').replace('</svg>', '').trim();

let js = '// Icônes Material (Apache 2.0). Fichier fabriqué par tools/assets.mjs.\nexport const ICONS = {\n';
for (const [key, name] of Object.entries(ICONS)) js += `  ${key}: '${svg(name)}',\n`;
fs.mkdirSync(new URL('js/', pub), { recursive: true });
fs.writeFileSync(new URL('js/icons.js', pub), js + '};\n');

fs.copyFileSync(new URL('@fontsource-variable/manrope/files/manrope-latin-wght-normal.woff2', mod), new URL('manrope.woff2', pub));
fs.copyFileSync(new URL('@fontsource-variable/manrope/files/manrope-latin-ext-wght-normal.woff2', mod), new URL('manrope-ext.woff2', pub));

// Logo commun aux apps : carré #5AB8FF, note #07111D. « maskable » : fond plein, Android découpe la forme.
const logo = (radius, scale) => Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
  <rect width="24" height="24" rx="${radius}" fill="#5AB8FF"/>
  <g fill="#07111D" transform="translate(12 12) scale(${scale}) translate(-12 -12)">${svg('round/music_note')}</g></svg>`);
fs.mkdirSync(new URL('icons/', pub), { recursive: true });
const png = (name, size, radius, scale) =>
  sharp(logo(radius, scale), { density: 72 * size / 24 }).resize(size, size).png().toFile(new URL(`icons/${name}.png`, pub).pathname);
await png('192', 192, 6.5, 0.62);
await png('512', 512, 6.5, 0.62);
await png('maskable', 512, 0, 0.5);
await png('apple', 180, 0, 0.58);
