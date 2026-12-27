# million.py DATABASE: adds a million made-up names to an index that srw made.
# press.py measures from a key to the pixels that show the found name.
import ctypes as C, random, sqlite3, statistics, sys, time


def million(database):
    db = sqlite3.connect(database)
    root, = db.execute("select path from roots").fetchone()
    words = "report photo invoice note draft scan holiday music setup backup".split()
    random.seed(1)
    folders = [(1000 + n, root + b"/made-up/%05d/" % n) for n in range(10000)]
    db.executemany("insert into path_parents values(?,?)", folders)
    def rows():
        for n in range(1_000_000):
            name = f"{random.choice(words)} {random.choice(words)} {n}.txt"
            yield (1, 1000 + n % 10000, name.encode(), name, 0)
    db.executemany(
        "insert into entries(root_id,parent_id,path,search_key,kind) values(?,?,?,?,?)", rows())
    db.execute("update roots set entry_count=entry_count+1000000")
    db.execute("insert into name_search(name_search) values('rebuild')")
    db.commit()
    db.execute("pragma wal_checkpoint(truncate)")


def measure(left, top, width, height, tries):
    X, T = C.CDLL("libX11.so.6"), C.CDLL("libXtst.so.6")
    X.XOpenDisplay.restype = C.c_void_p
    X.XDefaultRootWindow.restype = C.c_ulong
    X.XDefaultRootWindow.argtypes = [C.c_void_p]
    X.XStringToKeysym.restype = C.c_ulong
    X.XKeysymToKeycode.argtypes = [C.c_void_p, C.c_ulong]
    X.XKeysymToKeycode.restype = C.c_ubyte

    class Image(C.Structure):
        _fields_ = [(n, C.c_int) for n in ("w", "h", "xo", "fmt")] + [("data", C.c_void_p)] + [
            (n, C.c_int) for n in ("bo", "bu", "bbo", "pad", "depth", "bpl")]

    X.XGetImage.restype = C.POINTER(Image)
    X.XGetImage.argtypes = [C.c_void_p, C.c_ulong, C.c_int, C.c_int, C.c_uint, C.c_uint, C.c_ulong, C.c_int]
    X.XDestroyImage.argtypes = [C.c_void_p]
    display = C.c_void_p(X.XOpenDisplay(None))
    screen = X.XDefaultRootWindow(display)

    def grab():
        image = X.XGetImage(display, screen, left, top, width, height, 0xFFFFFFFF, 2)
        raw = C.string_at(image.contents.data, image.contents.bpl * height)
        X.XDestroyImage(image)
        return raw

    def key(name, pause=True):
        code = X.XKeysymToKeycode(display, X.XStringToKeysym(name.encode()))
        for down in (1, 0):
            T.XTestFakeKeyEvent(display, code, down, 0)
        X.XFlush(display)
        if pause:
            time.sleep(1.2)

    shown = grab()
    times = []
    for _ in range(tries):
        # One letter more finds nothing; taking it away finds the name again.
        key("q")
        if grab() == shown:
            print("WRONG the name stayed with a letter that finds nothing")
            return
        start = time.monotonic()
        key("BackSpace", pause=False)
        while grab() != shown:
            if time.monotonic() - start > 5:
                print("WRONG the name did not come back")
                return
            time.sleep(0.002)
        times.append((time.monotonic() - start) * 1000)
        time.sleep(1.2)
    print("key to name, ms:", " ".join(f"{t:.0f}" for t in times),
          f"| median {statistics.median(times):.0f}, worst {max(times):.0f}")


if sys.argv[1] == "million":
    million(sys.argv[2])
else:
    measure(*map(int, sys.argv[2:]))
