"""Faux SB'Music, faux serveur MaMusique et fausses releases GitHub."""
import json, re, time, os
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import urlparse, parse_qs, unquote
LOG = []; CTL = {}
H = "http://10.0.2.2:8080"
def tr(i): return {"id": f"t{i}", "title": f"Titre {i}", "artist": {"id": "a1", "name": "Artiste Essai"}, "album": {"id": "al1", "title": "Album Essai"}, "duration": 60, "thumbnail": f"{H}/cover.jpg"}
T = [tr(i) for i in range(1, 5)]
AL = {"id": "al1", "title": "Album Essai", "artist": {"id": "a1", "name": "Artiste Essai"}, "image": f"{H}/cover.jpg", "year": "2024"}
AR = {"id": "a1", "name": "Artiste Essai", "image": f"{H}/cover.jpg"}
PL = {"id": "p1", "name": "Playlist Essai", "tracks_count": 4, "image": f"{H}/cover.jpg"}
def api(m, p, q):
    if p == "/me": return {"id": "u1", "name": "Testeur"}
    if m != "GET": return {"ok": True}
    if p == "/search": return {"tracks": T, "artists": [AR], "albums": [AL]}
    if p in ("/me/tracks",): return {"tracks": [{"track": t} for t in T], "total": 4}
    if p.endswith("/contains"): return [False] * len(q.get("ids", [""])[0].split(","))
    if p in ("/me/top/tracks", "/recommendations", "/me/player/recently-played") or p.endswith(("/top-tracks", "/tracks")): return {"tracks": T, "total": 4}
    if p in ("/me/albums", "/browse/new-releases") or p.endswith("/albums"): return {"albums": [AL], "total": 1}
    if p in ("/me/following", "/me/top/artists") or p.endswith("/related-artists"): return {"artists": [AR], "total": 1}
    if p == "/me/playlists": return {"playlists": [PL]}
    if p.startswith("/playlists/"): return {"playlist": {**PL, "tracks": T}}
    if p.startswith("/albums/"): return {"album": {**AL, "tracks": T}}
    if p.startswith("/artists/"): return {"artist": AR}
    if p.startswith("/tracks/"): return {"track": T[0]}
    return None
class S(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    def log_message(self, *a): pass
    def out(self, code, body, ctype="application/json", extra=()):
        if not isinstance(body, bytes): body = json.dumps(body).encode()
        self.send_response(code); self.send_header("Content-Type", ctype); self.send_header("Content-Length", str(len(body)))
        for k, v in extra: self.send_header(k, v)
        self.end_headers()
        try: self.wfile.write(body)
        except OSError: pass
    def file(self, path, ctype):
        d = open(path, "rb").read(); r = self.headers.get("Range")
        if r:
            a, b = re.match(r"bytes=(\d+)-(\d*)", r).groups(); a = int(a); b = int(b) if b else len(d) - 1
            if a >= len(d): return self.out(416, b"")
            return self.out(206, d[a:b + 1], ctype, [("Content-Range", f"bytes {a}-{min(b, len(d)-1)}/{len(d)}"), ("Accept-Ranges", "bytes")])
        self.out(200, d, ctype, [("Accept-Ranges", "bytes")])
    def do(self):
        n = int(self.headers.get("Content-Length") or 0); body = self.rfile.read(n) if n else b""
        u = urlparse(self.path); p = unquote(u.path); q = parse_qs(u.query); m = self.command
        LOG.append((m, p, body[:400].decode("utf8", "replace"), self.headers.get("Authorization")))
        if p == "/cover.jpg": return self.file("cover.jpg", "image/jpeg")
        if p == "/oauth/token": return self.out(200, {"access_token": "AT", "refresh_token": "RT", "expires_in": 360000})
        if p.startswith(("/oauth/", "/auth/")): return self.out(200, b"<h1>essai</h1>", "text/html")
        if p.startswith("/gh/releases/assets/"): return self.file("min2.apk", "application/octet-stream")
        if p == "/gh/releases":
            return self.out(200, [{"tag_name": "beta-2001", "draft": False, "prerelease": True, "body": "## Android\n- essai", "assets": [{"id": 1, "name": "MaMusique-2001.apk", "size": os.path.getsize("min2.apk")}]}] if CTL.get("release") else [])
        if p.startswith("/ma"):
            p = p[3:]
            if p == "/v1/session": return self.out(200, {"token": "DEV"})
            if p == "/v1/sync": return self.out(200, {"cursor": 1, "events": [], "more": False})
            if p == "/party" and m == "POST": return self.out(200, {"code": "ABCD", "token": "PT", "path": "/party/ABCD"})
            if m == "GET" and (p.startswith("/v1/player") or p.startswith("/party")):
                time.sleep(15); return self.out(200, {"rev": 1, "devices": [], "commands": [], "people": [], "guests": 0, "seq": 0})
            if m == "GET": return self.out(404, {"error": "absent"})
            return self.out(200, {})
        if p.startswith("/api/v1"):
            p = p[7:]
            if self.headers.get("Authorization") != "Bearer AT": return self.out(401, {"error": "token"})
            if p.startswith("/streams/"): return self.file(p[9:] + ".ogg", "audio/ogg")
            r = api(m, p, q)
            return self.out(200, r) if r is not None else self.out(404, {"error": "absent"})
        self.out(404, {"error": "absent"})
    do_GET = do_POST = do_PUT = do_DELETE = do
def start():
    import threading
    s = ThreadingHTTPServer(("0.0.0.0", 8080), S); s.daemon_threads = True
    threading.Thread(target=s.serve_forever, daemon=True).start()
