"""caps.py BINARY OUT WxH[@SCREEN] ...: pictures each engine screen of a small game at each game resolution."""
import hashlib, os, subprocess, sys, tempfile, time, shutil, random
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
GAME = '''
function _config() return {{ name = "Caps", game_id = "com.example.caps", game_width = {w}, game_height = {h} }} end
neko.menu_item("Skip level", function() end)
neko.menu_item("Add 10 coins", function() end)
neko.menu_item("Show the map", function() end)
function _init() neko.debug.set("player x", 123) neko.debug.set("state", "walking") end
function _update(dt) {err} end
function _draw(dt) gfx.clear(gfx.COLOR_DARK_BLUE)
  gfx.rect_fill({w}/4, {h}/4, {w}/2, {h}/2, gfx.COLOR_INDIGO) gfx.text("game text", 4, {h}-20, gfx.COLOR_WHITE) end
'''
ERR = 'local enemy = nil; enemy.hp = 1'
class Run:
    def __init__(s, binary, w, h, screen, err):
        s.dir = Path(f"/tmp/caps-{w}x{h}-{int(err)}"); shutil.rmtree(s.dir, True); s.dir.mkdir(); g = s.dir/"game"; g.mkdir()
        (g/"main.lua").write_text(GAME.format(w=w, h=h, err=ERR if err else ""))
        r, wr = os.pipe()
        s.x = subprocess.Popen(["Xvfb","-displayfd",str(wr),"-screen","0",screen+"x24","-nolisten","tcp"],pass_fds=[wr],stderr=subprocess.DEVNULL)
        os.close(wr); s.disp = ":"+os.fdopen(r).readline().strip()
        s.env = {k:v for k,v in os.environ.items() if not k.startswith("XDG_") and k!="WAYLAND_DISPLAY"}
        s.env.update(DISPLAY=s.disp, HOME=str(s.dir), LIBGL_ALWAYS_SOFTWARE="1")
        s.log = open(s.dir/"log","w")
        s.p = subprocess.Popen([binary,"dev",str(g)],cwd=s.dir,env=s.env,stdout=s.log,stderr=s.log)
        for _ in range(400):
            time.sleep(.05)
            ids = s.xd("search","--onlyvisible","--name","Caps",check=False)
            if ids: break
        else: raise SystemExit("no window "+(s.dir/"log").read_text())
        s.win = ids[0]; s.xd("windowfocus","--sync",s.win); time.sleep(1.5)
        s.slow = .12 if w*h < 1e6 else .5 if w*h < 4e6 else 1.3
    def xd(s,*a,check=True):
        return subprocess.run(["xdotool",*a],env=s.env,check=check,capture_output=True,text=True).stdout.split()
    def key(s,k,n=1):
        for _ in range(n):
            s.xd("keydown",k); time.sleep(s.slow); s.xd("keyup",k); time.sleep(s.slow)
    def files(s): return set(s.dir.rglob("*.png"))
    def shot(s):
        before = s.files(); s.key("F8")
        for _ in range(300):
            new = s.files()-before
            if new:
                f = new.pop(); n=-1
                while f.stat().st_size != n or n==0: n=f.stat().st_size; time.sleep(.08)
                return f
            time.sleep(.05)
        raise SystemExit("no shot "+(s.dir/"log").read_text())
    def window(s, out):
        subprocess.run(["import","-silent","-window",s.win,str(out)],env=s.env,check=True); return out
    def close(s):
        s.p.terminate(); s.p.wait(); s.x.terminate(); s.x.wait(); s.log.close(); shutil.rmtree(s.dir)
def pix(f):
    return hashlib.sha1(subprocess.run(["convert",str(f),"rgb:-"],check=True,capture_output=True).stdout).hexdigest()[:12]
def keep(run, out, name, many, want=4):
    seen = {}
    for _ in range(24 if many else 1):
        f = run.shot(); h = pix(f)
        if h not in seen: seen[h] = f; shutil.copy(f, out/f"{name}-{h}.png")
        if len(seen) >= want: break
        time.sleep(random.random()*.5)
def one(job):
    binary, out, spec, many = job
    size, _, screen = spec.partition("@"); w,h = map(int,size.split("x")); screen = screen or "1920x1080"
    out = Path(out)/size; out.mkdir(parents=True, exist_ok=True)
    r = Run(binary,w,h,screen,False); k = lambda n,m=many,want=4: keep(r,out,n,m,want)
    try:
        r.key("Escape"); k("top"); r.key("Down",4); r.key("Return"); k("settings")
        r.key("Down",3); r.key("Return"); k("input"); r.key("Return"); k("tester",False)
        r.key("Escape"); r.key("Down"); r.key("Return"); k("keys",False); r.key("x"); k("keys2",False)
        r.key("Escape"); r.key("Down"); r.key("Return"); k("pad",False)
        r.key("Escape",3); r.key("Down"); r.key("Return"); k("confirm")
        r.key("Escape",2); r.key("grave"); time.sleep(1); k("fps",many,3)
    finally: r.close()
    r = Run(binary,w,h,screen,True)
    try: f=r.window(out/"error.png"); os.rename(f, out/f"error-{pix(f)}.png")
    finally: r.close()
    return size
if __name__ == "__main__":
    b,out,*specs = sys.argv[1:]; many = os.environ.get("MANY")=="1"
    with ThreadPoolExecutor(int(os.environ.get("J","3"))) as ex:
        for s in ex.map(one,[(b,out,x,many) for x in specs]): print("done",s,flush=True)
