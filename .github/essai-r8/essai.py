import subprocess, time, re, os, sys, traceback
sys.path.insert(0, os.path.dirname(__file__))
import serveur, uiautomator2 as u2
PKG = "com.ttroyal.mamusique"; os.makedirs("out", exist_ok=True)
def sh(c): return subprocess.run(["adb", "shell", c], capture_output=True, text=True).stdout
def adb(*a):
    r = subprocess.run(["adb", *a], capture_output=True, text=True); print("adb", *a, r.stdout.strip()[-200:], r.stderr.strip()[-200:]); return r
serveur.start(); adb("root"); time.sleep(3); adb("wait-for-device")
sh("settings put global package_verifier_enable 0; settings put global verifier_verify_adb_installs 0; settings put secure show_ime_with_hard_keyboard 0")
adb("install", "auto.apk")
d = u2.connect(); d.settings["wait_timeout"] = 12
RES = {}; label = ""
SHOTS = ("Accueil rempli", "Lecteur plein écran", "Page playlist", "Bibliothèque", "Page album", "Soirée avec QR code", "Radios (vraies)", "Podcasts (vrais)")
def shot(name):
    if name not in SHOTS: return
    import io, base64
    i = d.screenshot().convert("RGB"); i.thumbnail((400, 800)); b = io.BytesIO(); i.save(b, "JPEG", quality=70)
    print(f"IMG|{label}|{name}|" + base64.b64encode(b.getvalue()).decode(), flush=True)
def check(name, ok, info=""):
    RES.setdefault(name, {})[label] = bool(ok); print(("OK  " if ok else "NON ") + f"[{label}] {name} {info}", flush=True)
    if not ok:
        try: print("   À L'ÉCRAN :", re.findall(r'(?:text|content-desc)="([^"]{2,60})"', d.dump_hierarchy())[:40])
        except Exception as e: print("   dump", e)
    else: shot(name)
    try: d.screenshot(f"out/{label}-{len(RES[name]) and list(RES).index(name):02d}-{re.sub('[^a-z0-9]+','-',name.lower())}.png")
    except Exception as e: print("capture", e)
def step(name, f):
    try:
        r = f(); check(name, *(r if isinstance(r, tuple) else (r,)))
    except Exception as e:
        check(name, False, repr(e)[:300])
def has(t, s=12): return d(textContains=t).wait(timeout=s)
def tap(t, s=12): d(textContains=t).click(timeout=s)
def tab(t):
    e = d(description=t) if d(description=t).exists else d(text=t)
    e.click(timeout=10)
def desc(t, s=12): d(descriptionContains=t).click(timeout=s)
def session():
    s = sh("dumpsys media_session"); i = s.find(PKG); s = s[i:i + 5000]
    st = re.search(r"state=(?:PLAYING|PlaybackState \{state=)?\(?(\w+)", s); t = re.search(r"description=([^,\n]*)", s)
    playing = "state=PLAYING" in s or "{state=3" in s
    return playing, t and t.group(1), st and st.group(0)
def playing(s=15):
    e = time.time() + s
    while time.time() < e:
        r = session()
        if r[0]: return True, str(r)
        time.sleep(1)
    return False, str(r)
def launch(): sh(f"am start -W -n {PKG}/.MainActivity"); time.sleep(3)
def login():
    sh(f"pm grant {PKG} android.permission.POST_NOTIFICATIONS"); launch()
    ok = has("Continuer avec Google"); check("Écran de connexion", ok)
    tap("Continuer avec Google"); time.sleep(6)
    sh(f"am start -n {PKG}/.MainActivity"); time.sleep(6)
    x = sh(f"cat /data/data/{PKG}/shared_prefs/oauth_pending.xml"); m = re.search(r'name="state">([^<]*)', x)
    if not m: return False, x
    sh(f"am start -a android.intent.action.VIEW -c android.intent.category.BROWSABLE -d 'com.mamusique.app://callback?code=C\\&state={m.group(1)}' {PKG}")
    return has("Testeur", 25), ""
def back(n=1):
    for _ in range(n): d.press("back"); time.sleep(1.2)
def scenario():
    step("Accueil rempli", lambda: (has("Testeur") and has("Playlist Essai"), ""))
    def search():
        tab("Recherche"); time.sleep(1); d(className="android.widget.EditText").click(); d.send_keys("essai", clear=True); time.sleep(4)
        return has("Titre 1")
    step("Recherche", search)
    def play():
        d.press("back") if "mInputShown=true" in sh("dumpsys input_method") else None
        d(text="Titre 2").click(timeout=10); return playing()
    step("Lecture d'un titre", play)
    def notif():
        n = sh("dumpsys notification --noredact"); return PKG in n and "MediaStyle" in n
    step("Notification de lecture", notif)
    def full():
        els = [e for e in d(text="Titre 2")]; max(els, key=lambda e: e.info["bounds"]["top"]).click()
        ok = d(description="Réduire").wait(timeout=8); return ok and d(description="Suivant").exists
    step("Lecteur plein écran", full)
    def nxt():
        a = session()[1]; desc("Suivant"); time.sleep(8); b = session(); return b[0] and a != b[1], f"{a} -> {b}"
    step("Titre suivant", nxt)
    def queue():
        desc("File d"); time.sleep(2); return has("File d")
    step("File d'attente", queue)
    sh(f"am force-stop {PKG}"); launch()
    def lib():
        tab("Bibliothèque"); time.sleep(3); return has("Playlist Essai")
    step("Bibliothèque", lib)
    def pl():
        tap("Playlist Essai"); time.sleep(3); return has("Titre 1") and has("Titre 4")
    step("Page playlist", pl); back()
    def art():
        tab("Recherche"); time.sleep(2)
        if not d(text="Album Essai").exists: d(className="android.widget.EditText").click(); d.send_keys("essai", clear=True); time.sleep(4); d.press("back") if "mInputShown=true" in sh("dumpsys input_method") else None
        d(scrollable=True).scroll.to(text="Album Essai") if not d(text="Album Essai").exists else None
        d(text="Album Essai").click(); time.sleep(3); return has("Titre 4")
    step("Page album", art); back()
    return
    def radio():
        tab("Radios"); time.sleep(8); n = len(re.findall(r'text="[^"]{3,}"', d.dump_hierarchy())); return n > 8, f"{n} textes"
    step("Radios (vraies)", radio)
    def onair():
        els = [e for e in d(className="android.widget.TextView") if 700 < e.info["bounds"]["top"] < 1500]; els[0].click(); time.sleep(3); return playing(25)
    step("Lecture d'une vraie radio", onair)
    def pod():
        tab("Podcasts"); time.sleep(8); n = len(re.findall(r'text="[^"]{3,}"', d.dump_hierarchy())); return n > 8, f"{n} textes"
    step("Podcasts (vrais)", pod)
    def party():
        tab("Accueil"); time.sleep(2); d(text="T").click(); d(text="Soirée").click(); time.sleep(2); tap("Lancer la soirée")
        time.sleep(1)
        ok = has("Soirée chez", 6)
        if not ok:
            for e in reversed(list(d(textContains="Lancer"))): e.click(); time.sleep(4); break
            ok = has("Soirée chez", 6)
        return ok
    step("Soirée avec QR code", party)
    def endparty():
        tap("Terminer"); time.sleep(1); d(text="Terminer")[-1].click(); time.sleep(3); return has("Testeur")
    step("Fin de soirée", endparty); launch()
    def trans():
        d(text="T").click(); time.sleep(1); e = d(textContains="Transitions :"); seen = []
        for _ in range(5):
            t = e.get_text(); seen.append(t)
            if "DJ" in t: break
            e.click(); time.sleep(1)
        back(); return "DJ" in seen[-1], str(seen)
    step("Réglage mode DJ", trans)
    def auto():
        sh("logcat -c"); LOGN = len(serveur.LOG); sh("am start -n test.auto/.A"); time.sleep(74)
        l = sh("logcat -d -s AUTOTEST"); open(f"out/{label}-auto.txt", "w").write(l); print(l)
        global AUTO, LK; AUTO = l; LK = [x for x in serveur.LOG[LOGN:] if x[0] in ("PUT", "DELETE")]
        return "children tab/liked n=5" in l and "children playlist/p1 n=5" in l and "tab/home" in l and "error" not in l
    step("Android Auto : dossiers", auto)
    A = globals().get("AUTO", "")
    def g(k): m = re.search(rf"{k} title=(.*?) state=(\d+) queue=(\d+) actions=(\d+) art=(\w+)", A); return m.groups() if m else ("", "", "0", "0", "")
    p, t, n, s, z = map(g, ("play", "transition", "next", "search", "pause"))
    check("Android Auto : lecture, file et boutons", p[0] == "Titre 2" and p[1] == "3" and int(p[2]) >= 4 and int(p[3]) >= 2, p)
    check("Android Auto : bouton j'aime", any("/me/tracks" in x[1] for x in LK), LK[:3])
    check("Mix DJ : passage au titre suivant", t[1] == "3" and t[0] != p[0], t)
    check("Android Auto : suivant", n[1] == "3" and n[0] != t[0], n)
    check("Commande vocale", s[1] == "3" and s[0].startswith("Titre"), s)
    check("Pause", z[1] == "2", z)
    launch()
    check("Écoutes envoyées au serveur", any(x[1] == "/ma/v1/sync" and '"played"' in x[2] or x[1] == "/ma/v1/sync" and "listen" in x[2] for x in serveur.LOG[N0:]))
def crashes():
    l = LOGS.read(); bad = [x for x in l.splitlines() if re.search(r"FATAL EXCEPTION|NoSuchMethod|NoSuchField|ClassNotFound|NoClassDef|VerifyError|AbstractMethodError|SerializationException|ClassCast|IncompatibleClassChange|Unable to instantiate|Unsatisfied", x)]
    mine = [x for x in bad if re.search(rf"\b({'|'.join(PIDS)})\b", x)] if PIDS else bad
    check("Aucun plantage", not mine, "\n".join(mine[:15]))
PIDS = set()
class Logs:
    def __init__(s): s.p = None
    def begin(s, l): s.f = f"out/{l}-logcat.txt"; s.h = open(s.f, "w"); s.p = subprocess.Popen(["adb", "logcat", "-v", "threadtime"], stdout=s.h, stderr=subprocess.DEVNULL)
    def read(s):
        s.p.kill(); s.h.close(); l = open(s.f, errors="replace").read()
        PIDS.clear(); PIDS.update(re.findall(rf"Start proc (\d+):{re.escape(PKG)}/", l)); PIDS.add(sh(f"pidof {PKG}").strip() or "0"); return l
LOGS = Logs()
def cold():
    v = []
    for _ in range(7):
        sh(f"am force-stop {PKG}"); time.sleep(1.5); m = re.search(r"TotalTime: (\d+)", sh(f"am start -W -n {PKG}/.MainActivity")); v.append(int(m.group(1))) if m else None; time.sleep(2)
    print(f"DEMARRAGE [{label}] ms", sorted(v), "médiane", sorted(v)[len(v) // 2], flush=True)
def vers(): return re.search(r"versionCode=(\d+)", sh(f"dumpsys package {PKG}")).group(1)
def main():
    global label, N0
    for f in ("full", "min", "min2"): print(f, os.path.getsize(f + ".apk"))
    label = "actuelle"; N0 = len(serveur.LOG); LOGS.begin(label); adb("install", "full.apk"); step("Connexion", login); scenario(); crashes()
    launch(); print("ÉTAT avant mise à jour", session())
    label = "allégée"; N0 = len(serveur.LOG); LOGS.begin(label); r = adb("install", "-r", "min.apk"); launch()
    check("Mise à jour par-dessus l'app actuelle", "Success" in r.stdout and vers() == "2000"); check("Session gardée", has("Testeur", 20))
    x = session(); check("File gardée", d(textContains="Titre").exists, x)
    scenario(); crashes()
    label = "neuve"; N0 = len(serveur.LOG); LOGS.begin(label); sh(f"pm clear {PKG}"); step("Connexion", login); step("Accueil rempli", lambda: has("Playlist Essai"))
    def upd():
        sh(f"appops set {PKG} REQUEST_INSTALL_PACKAGES allow"); serveur.CTL["release"] = 1; sh(f"am force-stop {PKG}"); launch()
        if not has("Mise à jour prête", 40): return False, "pas proposée"
        d.screenshot("out/neuve-maj.png"); d(text="Installer").click(); time.sleep(5)
        for t in ("Update", "Install", "Mettre à jour"):
            if d(text=t).exists: d(text=t).click(); break
        for _ in range(30):
            if vers() == "2001": break
            time.sleep(1)
        print("AU PREMIER PLAN", sh("dumpsys activity activities | grep -E 'ResumedActivity|Hist '")[:900]); time.sleep(8); sh("am force-stop com.android.chrome"); launch()
        print("APRÈS", sh("dumpsys activity activities | grep -E 'ResumedActivity'"), "session", "tokens" in sh(f"cat /data/data/{PKG}/shared_prefs/auth*.xml")); return vers() == "2001" and has("Testeur", 20), vers()
    step("Mise à jour depuis l'app", upd); crashes()
    print("\n=== BILAN"); bad = 0
    for k, v in RES.items():
        print(f"{k:45}", {a: "oui" if b else "NON" for a, b in v.items()}); bad += any(not b for b in v.values())
    print("échecs", bad); return bad
try: sys.stdout.flush(); code = main()
except Exception: traceback.print_exc(); code = 99
sys.stdout.flush(); os._exit(1 if code else 0)
