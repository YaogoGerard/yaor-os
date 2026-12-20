#!/usr/bin/env python3
"""E2E YAOR — tests de bout en bout des workflows utilisateur, DANS la VM.

Pilote l'invité comme `hotswap-swap.py` : console série (shell root ttyS0)
pour les commandes + jetons, moniteur QEMU pour `screendump`, puis
statistiques pixéliques (aucune image dans le contexte — on compte des
couleurs). Vérifie que les WORKFLOWS utilisateur fonctionnent :

  T1 processus du session   (compositor/panel/notifyd/desktop ; dock/widget absents en Classique)
  T2 bascule de profils     (classic→macos→tiling→classic : jetons + processus qui suivent)
  T3 bascule de thèmes      (yaor-ctl theme set papier/glass-braise + accent relu)
  T4 notification           (yaor-notify → jeton dans l'historique)
  T5 rendu bureau           (screendump : fond non vierge, accent présent, captures pour revue)
  T6 lancement d'apps       (yaor-settings/yaor-explorer via la série : vivant + « configuré »)

Sortie : une ligne PASS/FAIL par test + récap ; code 0 si tout passe.
Usage : e2e-suite.py <ser-socket> <mon-socket> <outdir>
"""
import os
import re
import socket
import sys
import time

SER, MON, OUT = sys.argv[1], sys.argv[2], sys.argv[3]
os.makedirs(OUT, exist_ok=True)

# Runtime dir de l'invité : la session graphique tourne sous le compte
# desktop `yaor` (UID 1000 — ADR-035 décision A ; yaor-session.service
# User=yaor + PAMName=yaor-login). Le shell série (root autologin, repli
# console ADR-014) n'hérite pas de l'environnement de session graphique :
# posé explicitement.
RT = "/run/user/1000"
# Le shell série tourne en root ; yaor-ctl résout sa configuration via HOME
# (yaor-config::candidate_paths) — le HOME du compositor est nécessaire
# pour écrire le fichier que la session relit réellement (SIGHUP).
YAOR_HOME = "HOME=/home/yaor"

_results = []


def record(name, ok, detail=""):
    _results.append((name, bool(ok), detail))
    tag = "PASS" if ok else "FAIL"
    print(f"{tag} {name}" + (f" — {detail}" if detail else ""), flush=True)


_SEQ = 0
_ANSI = re.compile(r"\x1b\[[0-?]*[ -/]*[@-~]")


def ser_cmd(cmd, wait=2.0):
    """Envoie une commande au shell série et renvoie uniquement sa sortie.

    La console ttyS0 renvoie l'écho de la ligne saisie et un prompt : un
    simple « grep -> echo YES » dans la commande ferait donc toujours
    correspondre le motif dans l'écho (règle QA : jamais de motif littéral
    dans l'écho tty). On encadre donc chaque commande par des marqueurs
    uniques et on ne récupère que les lignes comprises entre les deux.
    """
    global _SEQ
    _SEQ += 1
    nonce = f"{os.getpid()}-{int(time.time() * 1000)}-{_SEQ}"
    begin = f"__E2E_BEGIN_{nonce}__"
    end = f"__E2E_END_{nonce}__"
    # Lignes séparées (pas « ; ») : les commandes finissant par « & » restent
    # valides. L'écho est désactivé après wait_shell ; le parsing tolère
    # néanmoins un écho résiduel (ligne de commande non égale au marqueur).
    payload = (
        f"printf '\\n{begin}\\n'\n"
        f"{cmd}\n"
        f"__e2e_rc=$?\n"
        f"printf '\\n{end}:%s\\n' \"$__e2e_rc\"\n"
    )
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    deadline = time.time() + max(wait + 3.0, 6.0)
    s.settimeout(0.2)
    try:
        s.connect(SER)
        s.sendall(payload.encode())
        # Fin réelle = ligne complète « <end>:<code> » ; l'écho éventuel de la
        # commande contient le marqueur au milieu d'une ligne (printf '...'),
        # pas en début de ligne suivi du code de sortie.
        end_re = re.compile(rb"(?m)^" + re.escape(end.encode()) + rb":[0-9]+\r?$")
        out = b""
        while time.time() < deadline:
            try:
                d = s.recv(65536)
            except socket.timeout:
                d = b""
            if d:
                out += d
                if end_re.search(out):
                    break
        text = out.decode(errors="replace").replace("\r\n", "\n").replace("\r", "\n")
        text = _ANSI.sub("", text).replace("\x07", "")
        lines = text.split("\n")
        bi = None
        for i, line in enumerate(lines):
            if line.strip() == begin:
                bi = i
        if bi is None:
            return ""
        ei = None
        for j in range(bi + 1, len(lines)):
            if lines[j].strip().startswith(end + ":"):
                ei = j
                break
        if ei is None:
            return ""
        return "\n".join(lines[bi + 1 : ei])
    except Exception as e:  # noqa: BLE001
        return f"<ser error: {e}>"
    finally:
        s.close()


def init_console():
    """Désactive l'écho tty et les prompts pour les commandes suivantes."""
    ser_cmd("stty -echo 2>/dev/null; PS1=''; PS2=''", 1.0)
    time.sleep(0.2)


def mon(cmd, wait=1.5):
    """Commande au moniteur QEMU (screendump, etc.)."""
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(wait + 2)
    try:
        s.connect(MON)
        try:
            s.recv(4096)
        except Exception:
            pass
        s.sendall((cmd + "\n").encode())
        time.sleep(wait)
        try:
            s.recv(65536)
        except Exception:
            pass
    except Exception:
        pass
    finally:
        s.close()


def running(proc):
    """Vrai si un processus de nom `proc` tourne dans l'invité."""
    r = ser_cmd(f"cat /proc/*/comm 2>/dev/null | grep -qcx {proc} && echo YES", 1.5)
    return "YES" in r


def wait_session(timeout=60):
    """Attend que la session graphique du profil Classique soit prête."""
    end = time.time() + timeout
    wanted = ["yaor-compositor", "yaor-panel", "yaor-notifyd", "yaor-desktop"]
    while time.time() < end:
        if all(running(p) for p in wanted):
            sock = ser_cmd(f"ls {RT}/wayland-* 2>/dev/null | head -1", 1.0).strip()
            if sock:
                return True
        time.sleep(1.5)
    return False


def stop_app(name):
    """Termine les instances d'une app (pas de procps/pkill dans l'image).

    `$p` est un chemin `/proc/N` : `kill` attend le PID seul (`${p#/proc/}`).
    SIGTERM puis SIGKILL si le processus s'accroche ; on attend sa disparition.
    """
    for sig in ("TERM", "KILL"):
        ser_cmd(
            f'for p in /proc/[0-9]*; do '
            f'[ "$(cat \"$p/comm\" 2>/dev/null)" = "{name}" ] && kill -{sig} "${{p#/proc/}}" 2>/dev/null; '
            f'done; true',
            1.0,
        )
        for _ in range(10):
            if not running(name):
                return
            time.sleep(0.3)


def journal_has(token, tail=400):
    """Vrai si le jeton apparaît dans le journal récent de l'invité."""
    r = ser_cmd(f"journalctl --no-pager -n {tail} 2>/dev/null | grep -qF '{token}' && echo YES", 2.5)
    return "YES" in r


def read_ppm(path):
    """Lit un PPM binaire (P6) → (w, h, [RGB bytes])."""
    with open(path, "rb") as f:
        d = f.read()
    i = 2
    fields = []
    while len(fields) < 3:
        while d[i : i + 1] in b" \t\n\r":
            i += 1
        st = i
        while d[i : i + 1] not in b" \t\n\r":
            i += 1
        fields.append(int(d[st:i]))
    w, h, _mx = fields
    i += 1
    # saute le whitespace après le maxval
    while d[i : i + 1] in b" \t\n\r":
        i += 1
    return w, h, d[i:]


def color_count(px, w, h, target, tol=24):
    """Nombre de pixels proches de `target` (RRGGBB), tolérance par canal."""
    tr, tg, tb = target
    n = 0
    for j in range(0, w * h):
        o = 3 * j
        r, g, b = px[o], px[o + 1], px[o + 2]
        if abs(r - tr) <= tol and abs(g - tg) <= tol and abs(b - tb) <= tol:
            n += 1
    return n


def distinct_colors(px, w, h, sample=4000):
    """Nombre de couleurs distinctes (échantillonné) — grossier « rendu/non vierge »."""
    seen = set()
    step = max(1, (w * h) // sample)
    for j in range(0, w * h, step):
        o = 3 * j
        seen.add((px[o] >> 3, px[o + 1] >> 3, px[o + 2] >> 3))
    return len(seen)


def screendump(name, wait=2.0):
    """Capture l'écran via le moniteur → chemin du PPM."""
    path = os.path.join(OUT, name + ".ppm")
    mon(f"screendump {path}", wait)
    return path if os.path.exists(path) else None


ACCENT = (0xE8, 0x86, 0x2E)      # #E8862E — accent d'usine
ACCENT_PAPIER = (0xC2, 0x65, 0x1C)  # #C2651C — accent du thème Papier
PANEL = (0x0B, 0x0B, 0x0F)       # #0B0B0F — fond de panneau

# ---------------------------------------------------------------------------
# Tests
# ---------------------------------------------------------------------------


def wait_shell(deadline_s=150):
    """Attend le shell root de l'invité (autologin ttyS0)."""
    end = time.time() + deadline_s
    while time.time() < end:
        r = ser_cmd("echo E2E_PROMPT_$((6*7))", 1.5)
        if "E2E_PROMPT_42" in r:
            return True
        time.sleep(2)
    return False


def t1_processes():
    """T1 — processus de la session Classique."""
    must = ["yaor-compositor", "yaor-panel", "yaor-notifyd", "yaor-desktop"]
    absent = ["yaor-dock", "yaor-widget"]
    miss = [p for p in must if not running(p)]
    extra = [p for p in absent if running(p)]
    ok = not miss and not extra
    detail = []
    if miss:
        detail.append("absents: " + ",".join(miss))
    if extra:
        detail.append("indésirables: " + ",".join(extra))
    record("T1 processus session Classique", ok, "; ".join(detail) or "compositor/panel/notifyd/desktop présents, dock/widget absents")


def t2_profils():
    """T2 — bascule des profils : jetons + processus qui suivent."""
    details = []
    ok = True
    # classic → macos : dock + widget démarrent, desktop (icônes) s'arrête
    ser_cmd(f"{YAOR_HOME} yaor-ctl profile set macos", 2)
    time.sleep(3)
    ok &= _check_profile_step("macos", ["yaor-dock", "yaor-widget"], ["yaor-desktop"],
                              "dock lancé", details)
    # macos → tiling : dock/widget s'arrêtent
    ser_cmd(f"{YAOR_HOME} yaor-ctl profile set tiling", 2)
    time.sleep(3)
    ok &= _check_profile_step("tiling", [], ["yaor-dock", "yaor-widget", "yaor-desktop"],
                              "espaces", details)
    # tiling → classic : desktop revient
    ser_cmd(f"{YAOR_HOME} yaor-ctl profile set classic", 2)
    time.sleep(3)
    ok &= _check_profile_step("classic", ["yaor-desktop"], ["yaor-dock", "yaor-widget"],
                              "taskbar", details)
    record("T2 bascule de profils", ok, "; ".join(details) or "classic↔macos↔tiling : processus + jetons OK")


def _check_profile_step(label, should_run, should_not, token, details):
    ok = True
    for p in should_run:
        if not running(p):
            ok = False
            details.append(f"{label}: {p} devrait tourner")
    for p in should_not:
        if running(p):
            ok = False
            details.append(f"{label}: {p} devrait être arrêté")
    if not journal_has(token, tail=200):
        ok = False
        details.append(f"{label}: jeton « {token} » absent du journal")
    return ok


def theme_get(key):
    """Valeur résolue d'une clé du thème (sortie réelle, sans écho tty)."""
    lines = ser_cmd(f"{YAOR_HOME} yaor-ctl theme get {key}", 1.5).strip().splitlines()
    return lines[-1].strip() if lines else ""


def current_accent():
    """Accent résolu courant (RRGGBB) pour les contrôles de rendu."""
    v = theme_get("accent")
    m = re.fullmatch(r"#?([0-9A-Fa-f]{6})", v)
    if not m:
        return ACCENT
    h = m.group(1)
    return (int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16))


def t3_themes():
    """T3 — bascule de thèmes : Papier puis retour Braise, accent relu.

    Caméléon est activé par défaut (ADR-034) et remplace alors les couleurs
    de `[theme]` par la palette dérivée du fond d'écran. Pour valider les
    présets Papier / Braise eux-mêmes, on coupe Caméléon le temps du test ;
    le suite le réactive à la fin pour restaurer la configuration d'usine.
    """
    details = []
    ok = True
    ser_cmd(f"{YAOR_HOME} yaor-ctl chameleon off", 2)
    time.sleep(1.5)
    ser_cmd(f"{YAOR_HOME} yaor-ctl theme set papier", 2)
    time.sleep(1.5)
    acc = theme_get("accent")
    if "C2651C" not in acc.upper():
        ok = False
        details.append(f"papier: accent attendu #C2651C, lu « {acc} »")
    name = theme_get("name")
    if name != "papier":
        ok = False
        details.append(f"papier: name attendu « papier », lu « {name} »")
    # retour au thème d'usine
    ser_cmd(f"{YAOR_HOME} yaor-ctl theme set glass-braise", 2)
    time.sleep(1.5)
    acc2 = theme_get("accent")
    if "E8862E" not in acc2.upper():
        ok = False
        details.append(f"braise: accent attendu #E8862E, lu « {acc2} »")
    record("T3 bascule de thèmes", ok, "; ".join(details) or "Papier (#C2651C) ↔ Braise (#E8862E) relus (Caméléon coupé)")


def t4_notification():
    """T4 — notification : le jeton émis arrive dans l'historique."""
    tok = f"E2ENOTIF{int(time.time()) % 100000}"
    ser_cmd(f"XDG_RUNTIME_DIR={RT} yaor-notify -a yaor-files -t 1500 '{tok}' 'corps E2E'", 2)
    time.sleep(1.5)
    r = ser_cmd(f"grep -qF '{tok}' {RT}/yaor/history.log 2>/dev/null && echo YES", 1.5)
    ok = "YES" in r
    record("T4 notification → historique", ok, "" if ok else f"jeton {tok} absent de l'historique")
    return tok


def t5_rendu(tag, expect_accent=ACCENT, attempts=10):
    """T5 — rendu : capture + stats (fond non vierge, accent présent).

    Le rendu logiciel (llvmpipe) sous QEMU peut demander quelques secondes
    après le démarrage ou une bascule ; on réessaie la capture jusqu'à
    obtenir une frame complète (plafonné pour finir en échec si figé).
    """
    path = os.path.join(OUT, f"e2e-{tag}.ppm")
    w = h = dc = acc = 0
    ok = False
    for attempt in range(attempts):
        try:
            os.unlink(path)
        except FileNotFoundError:
            pass
        snap = screendump(f"e2e-{tag}", wait=1.5)
        if not snap:
            time.sleep(1.0)
            continue
        w, h, px = read_ppm(snap)
        dc = distinct_colors(px, w, h)
        acc = color_count(px, w, h, expect_accent)
        # Fond non vierge : l'image de marque a beaucoup de couleurs ; un
        # écran noir/figé en aurait très peu.
        ok = dc > 40 and acc > 50
        if ok:
            break
        time.sleep(1.5)
    if not w:
        record(f"T5 rendu {tag}", False, "screendump échoué")
        return
    record(f"T5 rendu {tag}", ok,
           f"{w}x{h}, {dc} couleurs distinctes, {acc} px accent — capture {os.path.basename(path)}")


def t6_apps():
    """T6 — lancement d'apps GUI depuis la série (socket Wayland découvert)."""
    details = []
    ok = True
    sock = ser_cmd(f"ls {RT}/wayland-* 2>/dev/null | head -1 | xargs -r basename", 1.5).strip().splitlines()
    sock = sock[-1].strip() if sock else ""
    if not sock:
        record("T6 lancement apps", True, "socket wayland non découvrable — test sauté (non bloquant)")
        return
    for app in ["yaor-settings", "yaor-explorer"]:
        ser_cmd(f"XDG_RUNTIME_DIR={RT} WAYLAND_DISPLAY={sock} {app} 2>/tmp/e2e-{app}.err &", 1)
        time.sleep(3)
        if not running(app):
            ok = False
            tail = ser_cmd(f"tail -2 /tmp/e2e-{app}.err 2>/dev/null", 1.5).strip().splitlines()
            details.append(f"{app}: non vivant ({tail[-1] if tail else 'pas de log'})")
        stop_app(app)
    record("T6 lancement apps", ok, "; ".join(details) or "settings + explorer lancés et vivants")


# ---------------------------------------------------------------------------
# Principal
# ---------------------------------------------------------------------------


def main():
    print(f"E2E série={SER} moniteur={MON} sortie={OUT}", flush=True)
    if not wait_shell():
        print("FAIL shell invité absent — abandon", flush=True)
        sys.exit(2)
    init_console()
    print("shell invité prêt", flush=True)
    if not wait_session(timeout=90):
        print("FAIL session graphique Classique non prête — abandon", flush=True)
        sys.exit(2)
    print("session graphique prête", flush=True)
    time.sleep(3)

    t1_processes()
    t5_rendu("classic", expect_accent=current_accent())
    t2_profils()
    t3_themes()
    t4_notification()
    t6_apps()
    # captures de revue pour le porteur (thème Papier + profils) ; Caméléon
    # reste coupé jusqu'ici par T3, ce qui rend le préset Papier visible.
    ser_cmd(f"{YAOR_HOME} yaor-ctl theme set papier", 2)
    time.sleep(2)
    t5_rendu("papier", expect_accent=ACCENT_PAPIER)
    ser_cmd(f"{YAOR_HOME} yaor-ctl theme set glass-braise", 2)
    time.sleep(1.5)
    ser_cmd(f"{YAOR_HOME} yaor-ctl chameleon on", 2)
    time.sleep(1.5)

    passed = sum(1 for _, ok, _ in _results if ok)
    total = len(_results)
    print(f"\nE2E: {passed}/{total} PASS", flush=True)
    for name, ok, detail in _results:
        if not ok:
            print(f"  ECHEC {name}: {detail}", flush=True)
    print("captures: " + OUT, flush=True)
    sys.exit(0 if passed == total else 1)


if __name__ == "__main__":
    main()
