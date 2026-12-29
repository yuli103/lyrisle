"""把 @fontsource 的網頁字型切片合併成 src-tauri/fonts 裡的字型檔。

只有要換字型時才需要執行。先安裝工具和字型來源（不寫進 package.json），再執行 python scripts/fonts.py：

    pip install fonttools brotli
    npm install --no-save @fontsource/{shippori-mincho,noto-serif-tc,zen-maru-gothic,huninn,klee-one,lxgw-wenkai-tc,yusei-magic,iansui}@6.0.0
    npm install --no-save @fontsource/{chakra-petch,noto-sans-tc,noto-sans-jp}@6.0.1

安裝畫面的字型只需要 fonttools，改了 crates/setup/src/main.rs 的文字後執行：

    python scripts/fonts.py title

合併後改用自己的名稱：OFL 規定改過的字型不能沿用保留名稱，也避免和系統裝的同名字型混淆。
"""
import glob
import os
import sys
import tempfile
from concurrent.futures import ProcessPoolExecutor

from fontTools import merge, subset
from fontTools.ttLib import TTFont

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
SOURCE = os.path.join(ROOT, "node_modules/@fontsource")
TARGET = os.path.join(ROOT, "src-tauri/fonts")
FONTS = [
    ("shippori-mincho", 600, "Lyrics Mincho JP"),
    ("noto-serif-tc", 600, "Lyrics Mincho TC"),
    ("zen-maru-gothic", 700, "Lyrics Round JP"),
    ("huninn", 400, "Lyrics Round TC"),
    ("klee-one", 600, "Lyrics Kai JP"),
    ("lxgw-wenkai-tc", 700, "Lyrics Kai TC"),
    ("yusei-magic", 400, "Lyrics Hand JP"),
    ("iansui", 400, "Lyrics Hand TC"),
    # 戰術介面：有切角的英文和數字，中文和日文用同樣粗細的黑體
    ("chakra-petch", 600, "Lyrics Signal"),
    ("noto-sans-tc", 600, "Lyrics Signal TC"),
    ("noto-sans-jp", 600, "Lyrics Signal JP"),
]


def borrow(parts, temp):
    """Noto Sans TC 的切片沒有全形標點，從日文的拿；逗號移到格子中間，才是繁體中文的寫法"""
    have = set().union(*(TTFont(p).getBestCmap() for p in parts))
    for file in glob.glob(f"{SOURCE}/noto-sans-jp/files/*-600-normal.woff2"):
        font = TTFont(file)
        cmap = font.getBestCmap()
        if 0xFF0C not in cmap:
            continue
        cutter = subset.Subsetter(subset.Options(layout_features=[], hinting=False))
        cutter.populate(unicodes=[c for c in cmap if 0xFF01 <= c <= 0xFF5E and c not in have])
        cutter.subset(font)
        for table in ("GSUB", "GPOS", "GDEF", "STAT", "gasp"):
            if table in font:
                del font[table]
        comma = font.getBestCmap()[0xFF0C]
        glyph = font["glyf"][comma]
        x, y = 500 - (glyph.xMin + glyph.xMax) // 2, 370 - (glyph.yMin + glyph.yMax) // 2
        glyph.coordinates.translate((x, y))
        glyph.recalcBounds(font["glyf"])
        wide, left = font["hmtx"][comma]
        font["hmtx"][comma] = (wide, left + x)
        if "vmtx" in font:
            high, top = font["vmtx"][comma]
            font["vmtx"][comma] = (high, top - y)
        font.flavor = None
        out = os.path.join(temp, "borrowed.ttf")
        font.save(out)
        return out
    raise SystemExit("noto-sans-jp 裡找不到全形逗號")


def build(job):
    package, weight, name = job
    files = glob.glob(f"{SOURCE}/{package}/files/*-{weight}-normal.woff2")
    # 拉丁字母要在最前面，行高才會用主要的那一份
    files = sorted(files, key=lambda f: ("-latin-%d" % weight not in f, f))
    with tempfile.TemporaryDirectory() as temp:
        parts = []
        for i, file in enumerate(files):
            font = TTFont(file)
            options = subset.Options(layout_features=["vert"], glyph_names=False, notdef_outline=True, hinting=False)
            options.drop_tables += ["GPOS", "GDEF", "kern", "STAT", "gasp", "DSIG"]
            cutter = subset.Subsetter(options)
            cutter.populate(unicodes=font.getBestCmap().keys())
            cutter.subset(font)
            font.flavor = None
            parts.append(os.path.join(temp, f"{i}.ttf"))
            font.save(parts[-1])
        if package == "noto-sans-tc":
            parts.append(borrow(parts, temp))
        font = merge.Merger().merge(parts)
    font["name"].names = []
    for key, text in {0: "見同資料夾的 LICENSE", 1: name, 2: "Regular", 3: name, 4: name, 6: name.replace(" ", "")}.items():
        font["name"].setName(text, key, 3, 1, 0x409)
    # 每種只有一個粗細，標成一般，系統才不會自己加粗
    font["OS/2"].usWeightClass = 400
    font["OS/2"].fsSelection = 0x40
    font["head"].macStyle = 0
    file = os.path.join(TARGET, name.replace(" ", "") + ".ttf")
    font.save(file)
    cmap = font.getBestCmap()
    tables = " ".join(t for t in ("GSUB", "vhea", "vmtx") if t in font)
    return f"{name}: {len(cmap)} 字, {os.path.getsize(file) / 1e6:.1f} MB, {tables}"


def title():
    """安裝程式在字型裝好之前就要用，所以另外帶一份只有用到的字的"""
    setup = os.path.join(ROOT, "src-tauri/crates/setup")
    letters = {chr(c) for c in range(0x20, 0x7F)} | {"・"}
    # 語言的名稱在 lang.rs
    for file in [*glob.glob(os.path.join(setup, "src/*.rs")), os.path.join(setup, "../render/src/lang.rs")]:
        with open(file, encoding="utf8") as source:
            letters |= set(source.read())
    for source, name in [
        ("LyricsMinchoTC.ttf", "title.ttf"),
        ("LyricsMinchoJP.ttf", "title-ja.ttf"),
        ("LyricsSignal.ttf", "signal.ttf"),
        ("LyricsSignalTC.ttf", "signal-tc.ttf"),
        ("LyricsSignalJP.ttf", "signal-ja.ttf"),
    ]:
        font = TTFont(os.path.join(TARGET, source))
        cutter = subset.Subsetter(subset.Options(name_IDs=["*"], hinting=False, layout_features=[]))
        cutter.populate(text="".join(letters))
        cutter.subset(font)
        font.save(os.path.join(setup, name))


if __name__ == "__main__":
    if sys.argv[1:] == ["title"]:
        title()
        sys.exit()
    os.makedirs(TARGET, exist_ok=True)
    with ProcessPoolExecutor(4) as pool:
        for line in pool.map(build, FONTS):
            print(line)
    with open(os.path.join(TARGET, "LICENSE"), "w", encoding="utf-8", newline="\n") as out:
        out.write("這些字型由下列字型合併而成，只改了名稱並移除用不到的排版資料，全部採用 SIL Open Font License 1.1。\n")
        for package, _, name in FONTS:
            with open(f"{SOURCE}/{package}/LICENSE", encoding="utf-8-sig") as text:
                out.write(f"\n\n==================== {name}（來源：{package}）====================\n\n{text.read()}")
