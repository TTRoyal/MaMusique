// Playlists toutes prêtes : top France, nouveautés, mode relax… Les titres viennent de playlists
// publiques de Deezer, tenues à jour par ses équipes, et sont cherchés sur SB'Music au moment de les jouer.
// Même liste et mêmes règles que pc/src/ready.rs et api/ReadyLists.kt : les modifier ensemble.
import { noise } from './reco.js';

/** Ordre des titres : TOP, un classement numéroté ; KEEP, celui de Deezer ; MIX, tiré au sort chaque jour. */
const GROUPS_RAW = [
  // <catalogue>
  ['Classements', 'TOP', [
    ['top-france', 'Top France', 'Les plus écoutés en France', '#3D78C2', 'barres', 'note', 1109890291],
    ['top-monde', 'Top Monde', 'Les plus écoutés dans le monde', '#2E7D6B', 'disque', 'note', 3155776842],
    ['tendances', 'Tendances TikTok', 'Ce qui tourne en ce moment', '#983A3A', 'bandes', 'eclair', 1589484015],
    ['top-usa', 'Top USA', 'Les plus écoutés aux États-Unis', '#4A5A8A', 'barres', 'note', 1313621735],
    ['top-uk', 'Top Royaume-Uni', 'Les plus écoutés au Royaume-Uni', '#7A4A2C', 'barres', 'note', 1111142221],
    ['top-belgique', 'Top Belgique', 'Les plus écoutés en Belgique', '#A87820', 'barres', 'note', 1266968331],
    ['top-espagne', 'Top Espagne', 'Les plus écoutés en Espagne', '#B5562B', 'barres', 'note', 1116190041],
  ]],
  ['Nouveautés', 'KEEP', [
    ['nouveautes', 'Nouveautés', 'Les sorties du vendredi', '#4E7F37', 'sommets', 'eclair', 1478649355],
    ['nouveautes-rap', 'Nouveautés rap', 'Le rap français du moment', '#983A3A', 'damier', 'eclair', 1071669561],
    ['nouveautes-electro', 'Nouveautés électro', 'Les derniers sons électro', '#3F5F9E', 'bandes', 'eclair', 2143562442],
    ['nouveautes-chanson', 'Nouveautés chanson', 'La chanson française d’aujourd’hui', '#35708F', 'vagues', 'eclair', 957995855],
    ['rnb', 'R&B du moment', 'Les hits R&B en France', '#8A6420', 'disque', 'coeur', 1384018035],
  ]],
  ['Détente', 'MIX', [
    ['relax', 'Mode relax', 'Électro douce pour souffler', '#2E7D6B', 'vagues', 'lune', 1290316405],
    ['chill', 'Chill', 'Tranquille, sans s’endormir', '#4A628F', 'vagues', 'casque', 1925105902],
    ['lofi', 'Lo-fi', 'Des beats calmes en fond', '#56606F', 'disque', 'casque', 3338949242],
    ['concentration', 'Concentration', 'Pour travailler sans paroles', '#3D78C2', 'damier', 'casque', 2269069702],
    ['sommeil', 'Sommeil', 'Pour s’endormir doucement', '#4A5A8A', 'uni', 'lune', 733113466],
    ['reveil', 'Réveil en douceur', 'Pour commencer la journée', '#A87820', 'sommets', 'soleil', 1996320602],
    ['trajet-du-soir', 'Trajet du soir', 'Pour rentrer tranquille', '#3F5F9E', 'bandes', 'lune', 1228632071],
    ['acoustique', 'Acoustique', 'Les tubes version guitare', '#7A4A2C', 'vagues', 'note', 9346933942],
    ['jazz', 'Jazz café', 'Du jazz pour le café', '#8A6420', 'disque', 'note', 1675392701],
    ['piano', 'Piano classique', 'Les grands airs au piano', '#4B566B', 'barres', 'note', 7058646664],
    ['melancolie', 'Mélancolie', 'Quand ça ne va pas fort', '#35708F', 'vagues', 'coeur', 1075547691],
    ['amour', 'Chansons d’amour', 'En français, pour deux', '#983A3A', 'uni', 'coeur', 1937746042],
  ]],
  ['Énergie', 'MIX', [
    ['sport', 'Mode sport', 'Pour ne rien lâcher', '#B5562B', 'sommets', 'sport', 12593959543],
    ['soiree', 'Soirée', 'Pour faire danser tout le monde', '#983A3A', 'disque', 'eclair', 1061059991],
    ['bonne-humeur', 'Bonne humeur', 'De la pop qui fait sourire', '#A87820', 'vagues', 'soleil', 1964085082],
    ['voiture', 'En voiture', 'À chanter sur la route', '#3D78C2', 'sommets', 'route', 9608345142],
    ['apero', 'Apéro', 'Pour recevoir les amis', '#B5562B', 'vagues', 'soleil', 1857335662],
    ['course', 'Course à pied', 'Un rythme pour courir', '#4E7F37', 'bandes', 'sport', 1459249921],
    ['rap-muscu', 'Rap muscu', 'Du rap français pour s’entraîner', '#56606F', 'barres', 'sport', 1605267425],
    ['fete', 'Party hits', 'Des tubes pour danser', '#3F5F9E', 'damier', 'eclair', 2097558104],
    ['douche', 'Sous la douche', 'À chanter très fort', '#35708F', 'uni', 'note', 1601999415],
    ['menage', 'Ménage', 'Pour que ça aille plus vite', '#2E7D6B', 'bandes', 'casque', 2018353622],
    ['cuisine', 'Cuisine', 'Pour préparer à manger', '#7A4A2C', 'disque', 'soleil', 3064335526],
    ['gaming', 'Gaming', 'Pour jouer', '#4A5A8A', 'damier', 'casque', 2298075882],
  ]],
  ['Époques', 'MIX', [
    ['annees-80', 'Années 80', 'Les tubes des années 80', '#8A6420', 'bandes', 'note', 867825522],
    ['annees-90', 'Années 90', 'Les tubes des années 90', '#2F6B4F', 'damier', 'note', 878989033],
    ['annees-2000', 'Années 2000', 'Les tubes des années 2000', '#3D78C2', 'disque', 'note', 11837091441],
    ['annees-2010', 'Années 2010', 'Les tubes des années 2010', '#983A3A', 'sommets', 'note', 715215865],
    ['annees-70', 'Années 70', 'Les tubes des années 70', '#B5562B', 'vagues', 'note', 1470022445],
    ['classiques-francais', 'Classiques français', 'La variété que tout le monde connaît', '#4A628F', 'vagues', 'coeur', 1420459465],
    ['france-80', 'France 80', 'Les tubes français des années 80', '#7A4A2C', 'disque', 'coeur', 791349661],
  ]],
  // </catalogue>
];
/** [{ name, lists: [{ id, name, about, color, motif, icon, deezer, order }] }] */
export const GROUPS = GROUPS_RAW.map(([name, order, lists]) => ({
  name, lists: lists.map(([id, title, about, color, motif, icon, deezer]) => ({ id, name: title, about, color, motif, icon, deezer, order })),
}));
const ALL = GROUPS.flatMap((g) => g.lists);
export const readyList = (id) => ALL.find((r) => r.id === id);

const FEATURED = 15;
/** Celles de l'accueil : la première de chaque groupe, puis la deuxième… */
export function featured() {
  const out = [];
  for (let i = 0; out.length < FEATURED; i++) for (const g of GROUPS) if (g.lists[i]) out.push(g.lists[i]);
  return out.slice(0, FEATURED);
}

export const READY_MAX = 50;
/** Les titres du jour, dans l'ordre où ils seront joués. */
export function ordered(r, songs, day) {
  if (r.order !== 'MIX') return songs.slice(0, READY_MAX);
  const at = new Map(songs.map((s) => [s, noise(`${r.id}:${day}`, `${s.title}|${s.artist}`)]));
  return [...songs].sort((a, b) => at.get(a) - at.get(b)).slice(0, READY_MAX);
}
