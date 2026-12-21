// Remplace la page d'autorisation SB'Music par la version Bleu nuit (maquette « autorisation »).
// Les boutons de la maquette cliquent sur les vrais boutons de la page : le formulaire reste celui de SB'Music.
(function () {
  // Pages de connexion / autorisation seulement : le reste du site SB'Music garde son style.
  var AUTH_PATH = /(oauth|login|signin|sign-in|connexion|auth|register|signup|callback|password|verify|2fa|mfa|consent)/;
  var MM_AUTH_URL = __AUTH_URL__;
  // Après une connexion (Google…), le site peut basculer sur son accueil sans recharger la page :
  // on surveille l'adresse et on revient sur la page d'autorisation (3 fois au plus).
  if (!window.__mmWatch) {
    window.__mmWatch = setInterval(function () {
      if (AUTH_PATH.test(location.pathname.toLowerCase())) return;
      var n = +(sessionStorage.getItem('mmBack') || 0);
      if (n >= 3) { clearInterval(window.__mmWatch); return; }
      sessionStorage.setItem('mmBack', n + 1);
      clearInterval(window.__mmWatch);
      location.replace(MM_AUTH_URL);
    }, 400);
  }
  if (!AUTH_PATH.test(location.pathname.toLowerCase())) return;
  if (document.getElementById('mm-root')) return;
  if (!document.getElementById('mm-style')) {
    var css = document.createElement('style');
    css.id = 'mm-style';
    css.textContent = __CSS__;
    (document.head || document.documentElement).appendChild(css);
  }

  function find(label) {
    var els = document.querySelectorAll('button, input[type="submit"], a');
    for (var i = 0; i < els.length; i++) {
      var t = (els[i].innerText || els[i].value || '').trim().toLowerCase();
      if (t === label) return els[i];
    }
    return null;
  }
  var allow = find('autoriser'), deny = find('refuser');
  if (!allow) return; // page de connexion ou autre : seul le style s'applique

  var known = {
    'user-read-profile': ['user', 'Voir ton profil', 'Nom et photo'],
    'user-library-read': ['heart', 'Voir ta bibliothèque', 'Titres et albums aimés'],
    'user-library-modify': ['heart', 'Modifier ta bibliothèque', 'Aimer ou retirer des titres et albums'],
    'playlist-read-private': ['list', 'Voir tes playlists', 'Y compris les privées'],
    'playlist-modify': ['list', 'Créer et modifier tes playlists', 'Ajouter ou retirer des titres'],
    'user-read-recently-played': ['clock', 'Voir tes écoutes récentes', 'Pour « Reprendre » sur l\'accueil'],
    'user-top-read': ['star', 'Voir tes artistes et titres préférés', 'Pour tes mix et suggestions'],
    'user-follow-read': ['user', 'Voir les artistes que tu suis', 'Pour ta bibliothèque'],
    'streaming': ['play', 'Lire la musique', 'Streaming dans l\'app']
  };
  var icons = {
    user: '<circle cx="12" cy="8" r="4"/><path d="M4 21c0-4 4-6 8-6s8 2 8 6"/>',
    heart: '<path d="M12 21s-7-4.5-9.5-9A5 5 0 0 1 12 6a5 5 0 0 1 9.5 6C19 16.5 12 21 12 21z"/>',
    list: '<path d="M4 6h12M4 12h12M4 18h8"/><circle cx="19" cy="17" r="2"/><path d="M21 17V9"/>',
    clock: '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>',
    star: '<path d="M12 3l2.7 5.6 6.1.9-4.4 4.3 1 6.1L12 17l-5.4 2.9 1-6.1-4.4-4.3 6.1-.9z"/>',
    play: '<circle cx="12" cy="12" r="9"/><path d="M10 8.5v7l6-3.5z"/>'
  };
  function esc(s) { var d = document.createElement('div'); d.textContent = s; return d.innerHTML; }
  var rows = '';
  var lis = document.querySelectorAll('li');
  for (var i = 0; i < lis.length; i++) {
    var raw = (lis[i].innerText || '').trim();
    if (!raw) continue;
    var k = known[raw.toLowerCase()] || ['star', raw, ''];
    rows += '<li class="mm-row"><span class="mm-ic"><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="#5AB8FF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">' + icons[k[0]] + '</svg></span>'
      + '<span class="mm-txt"><b>' + esc(k[1]) + '</b>' + (k[2] ? '<small>' + esc(k[2]) + '</small>' : '') + '</span></li>';
  }
  var root = document.createElement('div');
  root.id = 'mm-root';
  root.innerHTML =
    '<div class="mm-logos"><span class="mm-app"><svg width="30" height="30" viewBox="0 0 24 24" fill="none" stroke="#07111D" stroke-width="2.4"><path d="M9 18V5l12-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="18" cy="16" r="3"/></svg></span>'
    + '<svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="#2B4A7A" stroke-width="2.4"><path d="M7 7h12l-3-3M17 17H5l3 3"/></svg><span class="mm-sb">SB\'M</span></div>'
    + '<h1>Autoriser MaMusique ?</h1>'
    + '<p class="mm-lead">MaMusique veut accéder à ton compte SB\'Music. Tu ne verras cette page qu\'une fois : l\'app garde ta connexion.</p>'
    + '<div class="mm-cap">MAMUSIQUE POURRA</div><ul class="mm-list">' + rows + '</ul>'
    + '<div class="mm-actions">' + (deny ? '<button id="mm-deny" class="mm-ghost">Refuser</button>' : '') + '<button id="mm-allow">Autoriser</button></div>'
    + '<p class="mm-foot">Tu pourras retirer l\'accès à tout moment depuis ton compte SB\'Music.</p>';
  var css2 = document.createElement('style');
  css2.textContent =
    'body > *:not(#mm-root){display:none !important}'
    + '#mm-root{box-sizing:border-box;min-height:100vh;padding:28px 32px;display:flex;flex-direction:column;gap:14px;background:#0B1018}'
    + '#mm-root h1{margin:8px 0 0;font-size:26px}'
    + '.mm-logos{display:flex;align-items:center;gap:14px}'
    + '.mm-app,.mm-sb{width:56px;height:56px;border-radius:18px;display:flex;align-items:center;justify-content:center}'
    + '.mm-app{background:#5AB8FF}.mm-sb{background:#22304A;color:#F2F6FF;font-weight:800;font-size:15px}'
    + '.mm-lead{margin:0;font-size:14px;line-height:1.5;color:#A7B4CC}'
    + '.mm-cap{margin-top:8px;font-size:12px;font-weight:800;letter-spacing:.08em;color:#A7B4CC}'
    + '.mm-list{list-style:none;margin:0;padding:0;display:flex;flex-direction:column;gap:6px}'
    + '.mm-row{display:flex;align-items:center;gap:14px;padding:10px 12px;border-radius:14px;background:#151C28}'
    + '.mm-ic{width:34px;height:34px;border-radius:11px;background:#14284A;display:flex;align-items:center;justify-content:center;flex:none}'
    + '.mm-txt{display:flex;flex-direction:column;gap:1px}.mm-txt b{font-size:14px;color:#F2F6FF}.mm-txt small{font-size:12px;color:#A7B4CC}'
    + '.mm-actions{margin-top:auto;padding-top:12px;display:flex;gap:10px}'
    + '.mm-actions button{flex:2}.mm-actions .mm-ghost{flex:1;background:#22304A !important;color:#F2F6FF !important}'
    + '.mm-foot{margin:0;text-align:center;font-size:12px;color:#A7B4CC}';
  document.head.appendChild(css2);
  document.body.appendChild(root);
  document.getElementById('mm-allow').onclick = function () { allow.click(); };
  if (deny) document.getElementById('mm-deny').onclick = function () { deny.click(); };
})();
