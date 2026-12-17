#!/usr/bin/env python3
"""Échange à chaud dans l'invité QEMU (mécanisme de pré-revalidation) :
monte le média YAOR-HOTFIX, remplace /usr/bin/yaor-*, relance la session,
capture et statistiques pixéliques (aucune image dans le contexte).
Usage : hotswap-swap.py <ser-socket> <mon-socket> <sortie.ppm>"""
import socket, sys, time, collections

SER, MON, OUT = sys.argv[1], sys.argv[2], sys.argv[3]

def ser_cmd(cmd, wait=2.0):
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(wait + 2)
    s.connect(SER)
    s.sendall((cmd + "\n").encode())
    time.sleep(wait)
    out = b""
    try:
        while True:
            d = s.recv(65536)
            if not d:
                break
            out += d
    except Exception:
        pass
    s.close()
    return out.decode(errors="replace")

def mon(cmd, wait=1.5):
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(wait + 1)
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
    s.close()

# attendre le shell racine (autologin ttyS0)
deadline = time.time() + 120
prompt = False
while time.time() < deadline and not prompt:
    r = ser_cmd("echo PROMPT$", 1.5)
    prompt = "PROMPT$" in r
    time.sleep(2)
print("shell invité :", "prêt" if prompt else "ABSENT")

r = ser_cmd("mkdir -p /run/hot; for d in /dev/sr1 /dev/sr0 /dev/sdb /dev/vdb; do mount -t iso9660 -o ro \"$d\" /run/hot 2>/dev/null && break; done; ls /run/hot | head -20", 3)
print("montage hotfix :", r.strip()[-400:])
# La session doit être arrêtée AVANT la copie : sinon « Text file busy »
# (le compositor, le panel et le notifyd en cours d'exécution sont verrouillés).
r = ser_cmd("systemctl stop yaor-session; sleep 1; cp -a /run/hot/yaor-* /usr/bin/ && sync && echo SWAP_OK", 8)
print("échange :", r.strip()[-200:])
ser_cmd("systemctl start yaor-session && echo RESTART_OK", 4)
time.sleep(12)
mon("screendump " + OUT, 2)

d = open(OUT, "rb").read()
i = 2
f = []
while len(f) < 3:
    while d[i:i + 1] in b" \t\n\r":
        i += 1
    st = i
    while d[i:i + 1] not in b" \t\n\r":
        i += 1
    f.append(int(d[st:i]))
w, h, mx = f
i += 1
px = d[i:]
acc = pan = fg = 0
for j in range(0, w * h):
    c = (px[3 * j], px[3 * j + 1], px[3 * j + 2])
    if c == (0xE8, 0x86, 0x2E):
        acc += 1
    elif c == (0x0B, 0x0B, 0x0F):
        pan += 1
    elif c == (0xF2, 0xE8, 0xDC):
        fg += 1
print(f"capture {w}x{h} — accent {acc} px, panneau {pan} px, texte {fg} px")