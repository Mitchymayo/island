"""Uses Island the way a person does, with the real mouse and keyboard, and takes pictures.

Windows only, and it takes over the mouse, so it is meant for the test machine:
    python verify/drive.py <island.exe> <stand-in claude.exe> <folder for the pictures>
"""
import ctypes as c
import ctypes.wintypes as w
import json, os, shutil, subprocess, sys, time, urllib.request
from pathlib import Path

import websocket
from PIL import ImageGrab

exe, stand_in, out = (Path(p).resolve() for p in sys.argv[1:4])
out.mkdir(parents=True, exist_ok=True)
user = c.windll.user32
user.SetProcessDpiAwarenessContext(c.c_void_p(-4))
user.FindWindowW.restype = user.GetForegroundWindow.restype = user.WindowFromPoint.restype = w.HWND
user.SetForegroundWindow.argtypes = user.IsWindowVisible.argtypes = [w.HWND]
WIDE = user.GetSystemMetrics(0)
MID = WIDE // 2
BOX = 490 if WIDE < 1500 else 800
failed = []


def check(ok, what):
    print(("ok    " if ok else "FAIL  ") + what, flush=True)
    if not ok:
        failed.append(what)


def move(x, y, steps=12):
    p = w.POINT()
    user.GetCursorPos(c.byref(p))
    for i in range(1, steps + 1):
        user.SetCursorPos(int(p.x + (x - p.x) * i / steps), int(p.y + (y - p.y) * i / steps))
        user.mouse_event(1, 0, 0, 0, 0)
        time.sleep(0.012)


def button(down):
    user.mouse_event(2 if down else 4, 0, 0, 0, 0)
    time.sleep(0.06)


def click(x, y):
    move(x, y)
    button(True)
    button(False)


def keys(*codes):
    for k in codes:
        user.keybd_event(k, 0, 0, 0)
    for k in reversed(codes):
        user.keybd_event(k, 0, 2, 0)
    time.sleep(0.1)


def picture(name):
    ImageGrab.grab().save(out / f"{name}.png")


def until(test, secs=8):
    end = time.time() + secs
    while time.time() < end:
        try:
            got = test()
        except Exception:
            got = None
        if got:
            return got
        time.sleep(0.1)
    return None


class Page:
    """Reads the panel's page, to know where things are. All input goes through the mouse."""

    def __init__(self):
        def target():
            pages = json.load(urllib.request.urlopen("http://127.0.0.1:9222/json"))
            return next(p["webSocketDebuggerUrl"] for p in pages if p["type"] == "page")
        self.ws = websocket.create_connection(until(target, 40), suppress_origin=True)
        self.n = 0

    def __call__(self, js):
        self.n += 1
        ask = {"id": self.n, "method": "Runtime.evaluate", "params": {"expression": js, "returnByValue": True, "awaitPromise": True}}
        self.ws.send(json.dumps(ask))
        while True:
            got = json.loads(self.ws.recv())
            if got.get("id") == self.n:
                return got["result"]["result"].get("value")

    def spot(self, js):
        """The middle of an element, on the screen."""
        r = self(f"(() => {{ const e = {js}; if (!e) return null; const r = e.getBoundingClientRect(), d = devicePixelRatio; return [(r.x + r.width / 2) * d, (r.y + r.height / 2) * d] }})()")
        if not r:
            return None
        box = w.RECT()
        user.GetWindowRect(window(), c.byref(box))
        return int(box.left + r[0]), int(box.top + r[1])

    def button(self, text):
        return self.spot(f"[...document.querySelectorAll('button, [role=tab], [role=radio], label')].find(e => e.textContent.trim().startsWith({json.dumps(text)}) && e.getClientRects().length)")

    def press(self, text):
        at = until(lambda: self.button(text))
        if not at:
            check(False, f"there is a '{text}' button")
            return
        click(*at)
        time.sleep(0.5)

    def text(self):
        return self("document.body.innerText") or ""

    def open(self):
        return self("document.querySelector('.island').dataset.open") == "true"


def window():
    return user.FindWindowW(None, "Island")


def rest_on_bar():
    move(MID - 200, 300)
    move(MID, 2)


def leave():
    move(MID + 420, 560)


def set_clipboard(text, private=False):
    k = c.windll.kernel32
    k.GlobalAlloc.restype = k.GlobalLock.restype = c.c_void_p
    k.GlobalLock.argtypes = k.GlobalUnlock.argtypes = [c.c_void_p]
    user.SetClipboardData.argtypes = [w.UINT, c.c_void_p]

    def put(fmt, data):
        h = k.GlobalAlloc(2, len(data))
        c.memmove(k.GlobalLock(h), data, len(data))
        k.GlobalUnlock(h)
        user.SetClipboardData(fmt, h)
    until(lambda: user.OpenClipboard(None))
    user.EmptyClipboard()
    put(13, (text + "\0").encode("utf-16-le"))
    if private:
        put(user.RegisterClipboardFormatW(private), b"\0\0\0\0")
    user.CloseClipboard()
    time.sleep(0.9)


home = Path(os.environ["USERPROFILE"])
project = home / "source" / "repos" / "sample"
untrusted = home / "source" / "repos" / "untrusted-sample"
drop = home / "island-drop"
take = home / "island-take"


def writable(undo, path, _):
    os.chmod(path, 0o700)  # Git's own files are read-only.
    undo(path)


# Folder windows from an earlier run still show the folders as they were.
user.FindWindowExW.restype = w.HWND
old = None
while old := user.FindWindowExW(None, old and w.HWND(old), "CabinetWClass", None):
    user.PostMessageW(w.HWND(old), 0x10, 0, 0)
time.sleep(2)
for p in (project, untrusted, drop, take):
    shutil.rmtree(p, onexc=writable) if p.exists() else None
    p.mkdir(parents=True)
for n in ("stand-in-claude.json", "stand-in-claude.log"):
    (home / n).unlink(missing_ok=True)
for p in (project, untrusted):
    (p / "a.txt").write_text("a")
    for cmd in (["init", "-q"], ["add", "."], ["-c", "user.name=t", "-c", "user.email=t@example.com", "commit", "-qm", "a"]):
        subprocess.run(["git", "-C", str(p), *cmd], check=True)
os.utime(project, (time.time() + 60,) * 2)
claude = home / ".local" / "bin" / "claude.exe"
claude.parent.mkdir(parents=True, exist_ok=True)
check(not claude.exists(), "no Claude Code was there before")
shutil.copy(stand_in, claude)
(drop / "report.txt").write_text("hello")
(drop / "control.txt").write_text("hello")

# Lets this script read the page. The setting belongs to WebView2, not to Island, and stands in
# for what Island itself passes, so it is only made here.
import winreg
for root in (winreg.HKEY_CURRENT_USER, winreg.HKEY_LOCAL_MACHINE):
    k = winreg.CreateKey(root, r"Software\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments")
    winreg.SetValueEx(k, exe.name, 0, winreg.REG_SZ, "--remote-debugging-port=9222 --remote-allow-origins=*")
leave()
app = subprocess.Popen([str(exe)], env=dict(os.environ, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS="--remote-debugging-port=9222 --remote-allow-origins=*"))
drawn = until(lambda: max(ImageGrab.grab().getpixel((MID, 2))[:3]) < 60, 30)
check(drawn, "the bar shows by itself after starting")
picture("0-started")
print("running:", app.poll() is None, "window:", window(), "shown:", user.IsWindowVisible(window()))
print(subprocess.run(["powershell", "-NoProfile", "Get-CimInstance Win32_Process -Filter \"name='msedgewebview2.exe'\" | Select-Object -First 1 -Expand CommandLine"], capture_output=True, text=True).stdout)
print("running: listening", subprocess.run("netstat -ano | findstr 9222", shell=True, capture_output=True, text=True).stdout)
page = Page()
try:
    check(until(lambda: user.IsWindowVisible(window())), "the window is there")
    time.sleep(2)
    page("localStorage.clear()")
    page("localStorage.setItem('island.tour', '1')")
    page("location.reload()")
    time.sleep(2)
    picture("1-closed")
    check(not page.open(), "starts closed")
    again = subprocess.run([str(exe)], timeout=20)
    check(again.returncode == 0 and app.poll() is None, "a second copy closes itself")

    # Opening and closing.
    at = w.POINT(MID, 120)
    check(user.WindowFromPoint(at) != window(), "closed, clicks go to what is behind it")
    move(MID - 300, 2)
    move(MID + 300, 2, 16)
    time.sleep(0.6)
    check(not page.open(), "passing over the bar does not open it")
    move(MID, 2)
    button(True)
    button(False)
    time.sleep(1)
    check(not page.open(), "a click at the top edge does not open it")
    front = user.GetForegroundWindow()
    rest_on_bar()
    check(until(page.open, 3), "resting on the bar opens it")
    time.sleep(0.8)
    check(user.GetForegroundWindow() == front, "opening does not take the keyboard")
    time.sleep(2.2)
    picture("2-info")
    check("CPU" in page.text() and "…" not in page("document.querySelector('.grid').innerText"), "Info shows the numbers")
    leave()
    check(until(lambda: not page.open(), 3), "moving away closes it")
    time.sleep(0.6)
    picture("3-closed-again")

    # Info.
    rest_on_bar()
    until(page.open)
    time.sleep(0.5)
    page.press("CPU")
    until(lambda: page("document.querySelectorAll('.island li').length") >= 3)
    time.sleep(2.5)
    picture("4-busiest-apps")
    check(page("document.querySelectorAll('.island li').length") >= 3, "the busiest apps are listed")
    page.press("Back")
    page.press("MEM")
    check(until(lambda: page("document.querySelectorAll('.island li').length") >= 5), "what uses memory is listed")
    time.sleep(0.8)
    picture("5-memory")
    page.press("Back")
    page.press("5 min")
    check(until(lambda: "left" in page.text(), 3), "a timer starts")
    leave()
    time.sleep(2)
    picture("6-timer-while-closed")
    rest_on_bar()
    until(page.open)
    time.sleep(0.5)
    page.press("Cancel")

    # Clip.
    set_clipboard("first copied line")
    set_clipboard("second copied line")
    set_clipboard("hunter2", "ExcludeClipboardContentFromMonitorProcessing")
    set_clipboard("hunter3", "CanIncludeInClipboardHistory")
    page.press("Clip")
    time.sleep(2.2)
    picture("7-clip")
    text = page.text()
    check("first copied line" in text and "second copied line" in text, "copied text is kept")
    check("hunter" not in text, "text marked private is skipped")
    page.press("first copied line")
    got = subprocess.run(["powershell", "-NoProfile", "Get-Clipboard"], capture_output=True, text=True).stdout.strip()
    check(got == "first copied line", "clicking a line copies it again")

    # Agency.
    page.press("Agency")
    check(until(lambda: page("document.querySelector('[name=prompt]')?.offsetHeight") or 0), "Agency opens")
    check(until(lambda: "No sessions yet" in page.text()), "it reads the session list")
    click(*page.spot("document.querySelector('[name=prompt]')"))
    time.sleep(0.4)
    for ch in "make the app faster":
        keys(user.VkKeyScanW(ord(ch)) & 0xFF)
    check(until(lambda: page("document.querySelector('[name=prompt]').value") == "make the app faster", 3), "typing goes into the prompt")
    leave()
    time.sleep(1)
    check(page.open(), "it stays open while typing")
    page.press("Work")
    page.press("Rewrite")
    check(until(lambda: "Measure first" in (page("document.querySelector('[name=prompt]').value") or ""), 10), "the prompt is rewritten")
    time.sleep(0.6)
    picture("8-agency-rewritten")
    page.press("Launch 4")
    check(until(lambda: page("document.querySelectorAll('.bay').length") == 4, 15), "four sessions start")
    time.sleep(9)
    picture("9-agency-sessions")
    over = page("(e => e.scrollHeight - e.clientHeight)(document.querySelector('.bays').closest('.overflow-y-auto'))")
    check(over == 0, f"everything fits without a scrollbar ({over})")
    states = page("[...document.querySelectorAll('.bay b')].map(e => e.textContent).join()") or ""
    check("Needs you" in states and "Done" in states and "Working" in states, f"each state shows ({states})")
    log = [json.loads(l) for l in (home / "stand-in-claude.log").read_text(encoding="utf-8").splitlines()]
    starts = [l for l in log if l["args"][:1] == ["--bg"]]
    check(len(starts) == 4 and all(l["cwd"].lower() == str(project).lower() for l in starts), "they start in the chosen project")
    check(all('{"worktree":{"baseRef":"head"}}' in l["args"] and "\n" in l["args"][-1] for l in starts), "quotes and line breaks arrive whole")
    page("document.querySelector('[data-state=done] .bay-end').scrollIntoView()")
    click(*page.spot("document.querySelector('[data-state=done] .bay-end')"))
    check(until(lambda: page("document.querySelectorAll('.bay').length") == 3), "a finished session can be cleared")
    click(*page.spot("document.querySelector('[data-state=waiting] .bay-open')"))
    time.sleep(2.5)
    picture("10-agency-open-session")
    log = (home / "stand-in-claude.log").read_text(encoding="utf-8")
    check('"attach"' in log, "clicking a session opens it in a terminal")
    leave()
    time.sleep(1)
    click(MID + 420, 560)
    check(until(lambda: not page.open(), 4), "a click outside closes it after typing")
    time.sleep(0.3)
    picture("11-needs-you-while-closed")

    # Keyboard.
    move(MID + 420, 560)
    keys(0x11, 0x12, 0x20)
    check(until(page.open, 3), "Ctrl+Alt+Space opens it")
    time.sleep(0.6)
    check(user.GetForegroundWindow() == window(), "and gives it the keyboard")
    keys(0x11, 0x33)
    check(until(lambda: "second copied line" in page.text(), 3), "Ctrl+3 goes to the third tab")
    keys(0x1B)
    check(until(lambda: not page.open(), 3), "Escape closes it")
    check(user.GetForegroundWindow() != window(), "and the keyboard goes back")

    # Shelf: a real file, dragged from a File Explorer window and back out to another one.
    def explorer(folder, x):
        os.startfile(folder)

        def find():
            found = []

            @c.WINFUNCTYPE(c.c_bool, w.HWND, w.LPARAM)
            def look(h, _):
                name, text = c.create_unicode_buffer(64), c.create_unicode_buffer(200)
                user.GetClassNameW(w.HWND(h), name, 64)
                user.GetWindowTextW(w.HWND(h), text, 200)
                if name.value == "CabinetWClass" and folder.name in text.value:
                    found.append(h)
                return True
            user.EnumWindows(look, 0)
            return found and found[0]
        h = until(find, 20)
        if h:
            time.sleep(1.5)
            user.MoveWindow(w.HWND(h), x, 330, BOX, 390 if WIDE < 1500 else 640, True)
            user.SetForegroundWindow(h)
            time.sleep(1.5)
        return h

    a = explorer(drop, 10)
    b = explorer(take, WIDE - BOX - 10)
    check(a and b, "File Explorer windows opened")
    if a and b:
        import uiautomation as ui
        # First a drag that has nothing to do with Island, to know that dragging works here.
        r = ui.ControlFromHandle(a).ListItemControl(searchDepth=20, RegexName="control.*").BoundingRectangle
        user.SetForegroundWindow(a)
        time.sleep(0.5)
        move(r.left + 30, (r.top + r.bottom) // 2)
        time.sleep(0.3)
        button(True)
        time.sleep(0.3)
        move(r.left + 60, (r.top + r.bottom) // 2 + 10)
        move(WIDE - 250, 620, 40)
        time.sleep(0.6)
        picture("12-control-drag")
        button(False)
        check(until(lambda: (take / "control.txt").exists(), 6), "dragging between two folders works here")
        time.sleep(1)
        item = ui.ControlFromHandle(a).ListItemControl(searchDepth=20, RegexName="report.*")
        r = item.BoundingRectangle
        user.SetForegroundWindow(a)
        move(r.left + 30, (r.top + r.bottom) // 2)
        time.sleep(0.3)
        button(True)
        time.sleep(0.3)
        move(r.left + 60, (r.top + r.bottom) // 2 + 10)
        move(MID, 3, 30)
        for _ in range(12):  # A drag only counts as alive while the pointer moves.
            move(MID + 1, 3, 2)
            move(MID, 3, 2)
        check(until(page.open, 3), "a file dragged to the bar opens the panel")
        move(MID - 110, 150, 20)
        time.sleep(0.5)
        check(page("document.querySelector('[data-on=true]')?.textContent") == "Hold on the shelf", "the half under the pointer lights up")
        picture("12-drop-zones")
        button(False)
        check(until(lambda: "report.txt" in page.text(), 4), "the file is on the shelf")
        time.sleep(0.5)
        picture("13-shelf")
        check((drop / "report.txt").exists(), "the file itself did not move")
        row = page.spot("document.querySelector('.island li button')")
        if row:
            move(*row)
            button(True)
            move(row[0] + 12, row[1] + 4, 4)
            time.sleep(0.3)
            move(row[0] + 60, row[1] + 80, 10)
            move(WIDE - 250, 620, 30)
            time.sleep(0.5)
            picture("14-dragging-out")
            button(False)
            check(until(lambda: (take / "report.txt").exists(), 6), "dragged out, it lands in the other folder")
        picture("15-end")

        # A folder dropped on the right half opens Claude in it.
        leave()
        until(lambda: not page.open(), 4)
        up = explorer(project.parent, 10)
        r = ui.ControlFromHandle(up).ListItemControl(searchDepth=20, RegexName="^sample.*").BoundingRectangle
        move(r.left + 30, (r.top + r.bottom) // 2)
        time.sleep(0.3)
        button(True)
        time.sleep(0.3)
        move(r.left + 60, (r.top + r.bottom) // 2 + 10)
        move(MID, 3, 30)
        until(page.open, 3)
        move(MID + 110, 150, 20)
        time.sleep(0.5)
        button(False)

        def opened():
            last = json.loads((home / "stand-in-claude.log").read_text(encoding="utf-8").splitlines()[-1])
            return last["args"] == [] and last["cwd"].lower() == str(project).lower()
        check(until(opened, 8), "a folder dropped on the right half opens Claude in it")
        time.sleep(1)

    # A film or a game has the screen to itself.
    show = subprocess.Popen([sys.executable, "-c", "import tkinter as t; r=t.Tk(); r.title('Full'); r.attributes('-fullscreen', 1); r.configure(bg='#2f7'); r.mainloop()"])
    until(lambda: user.FindWindowW(None, "Full"))
    time.sleep(1)
    click(MID, 500)
    time.sleep(2)
    move(MID, 2)
    time.sleep(1.5)
    picture("15-full-screen-app")
    check(not user.IsWindowVisible(window()) and not page.open(), "a full-screen app is left alone")
    show.kill()
    leave()
    check(until(lambda: user.IsWindowVisible(window()), 5), "and the bar comes back after it")

    # A window dragged to the top edge is about to be maximized, so the panel stays away.
    n = subprocess.Popen(["notepad.exe"])
    h = until(lambda: user.FindWindowW("Notepad", None), 10)
    if h:
        user.MoveWindow(h, MID - 250, 300, 500, 300, True)
        user.SetForegroundWindow(h)
        time.sleep(0.8)
        move(MID - 40, 314)
        button(True)
        move(MID - 40, 100, 20)
        move(MID, 2, 20)
        time.sleep(1.2)
        check(not page.open(), "dragging a window to the top does not open it")
        button(False)
        leave()
        n.kill()
finally:
    picture("16-last")
    still = app.poll() is None
    check(still, "it did not crash")
    if still:
        app.kill()
    subprocess.run(["taskkill", "/F", "/IM", "claude.exe"], capture_output=True)
    time.sleep(1)
    claude.unlink(missing_ok=True)

print(f"\n{len(failed)} failed" if failed else "\nall passed")
sys.exit(bool(failed))
