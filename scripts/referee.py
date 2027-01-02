"""KiCad judges what BoardView writes. Run it with `npm run referee`.

For each project, KiCad saves its files. Then BoardView's library and KiCad each make the same edits to a copy:

- The boards have to be the same, letter for letter. KiCad's is edited with its own Python module. Two
  things don't count, as KiCad changes them each time it saves, also without any edit: the order of what is on the board,
  and a few numbers, such as 130.2 and 130.199999 by turns.
- Then everything on the board is turned, and flipped. KiCad has the last digit by turns here too, and it sorts what is in a
  part by its place, so those don't count.
- Parts get a new field and another reference. KiCad saves the board again, and nothing may change by that.
- Parts of libraries are placed: those of the projects, and some from each of KiCad's own. KiCad may find no difference between
  them and their library, and nothing may change when it saves them.
- Parts are brought up to date with libraries that were changed. KiCad may find no difference after that, and BoardView has to find
  each that KiCad found before.
- A new project is made, and gets sheets and pages. KiCad saves all of it again without a change, and lists the same sheets with the
  same titles. The sheets of the projects are put in another order, and that changes none of their connections.
- KiCad has no such module for schematics. It opens BoardView's sheets and saves them again, and nothing may change by
  that. Its netlist has to have the new values, and nothing else new, also when everything on them is turned, mirrored and
  moved.

It needs KiCad's own Python: referee.py <program> <kicad-cli> <folder with projects>...
With `--parts <number> <folder>...` instead of the projects, it places that many symbols and footprints of the libraries in the folders.
<program> is the example `referee` of src-tauri/kicad.
"""

import base64
import hashlib
import json
import os
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as xml
import zlib
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

FILES = (".kicad_pro", ".kicad_pcb", ".kicad_sch", ".kicad_sym", ".kicad_wks", ".kicad_dru")
# What has to be written in a special way.
VALUES = ['4k7 "x"', "10 µF \\ 5 %", "a (b) c", "two\nlines", "x" * 120]
# In nanometres. Less than a track is wide: KiCad gives a track the net of a pad that comes to lie on it.
MOVES = [(12347, -33331), (10000, 20000), (-15000, 100), (0, 10)]
ABOUT = (100, 70)
TURNS = {
    "turned by 90°": {"turn": {"about": ABOUT, "by": 90}},
    "turned by 37.5°": {"turn": {"about": ABOUT, "by": 37.5}},
    "flipped": {"mirror": {"about": ABOUT, "down": False}},
}
# BoardView turns what is on a sheet about a point of its grid.
ON_SHEET = [{"turn": {"about": (101.6, 101.6), "by": 90}}, {"mirror": {"about": (101.6, 101.6), "down": False}}, {"move": (12.7, -25.4)}]
NOT_ON_SHEET = ("lib_symbols", "sheet_instances", "symbol_instances", "group", "bus_alias")


class Fault(Exception):
    pass


def pieces(text):
    """What is directly inside the outermost brackets, each with the number of its first line."""
    found = [(1, [])]
    for n, line in enumerate(text.split("\n"), 1):
        if line.startswith("\t("):
            found.append((n, []))
        found[-1][1].append(line)
    # The last bracket goes with the file, not with whatever comes last.
    if found[-1][1][-2:] == [")", ""]:
        del found[-1][1][-2:]
    return [(n, tuple(lines)) for n, lines in found]


def differences(ours, kicads):
    """The pieces that only one of them has."""
    a, b = (Counter(p for _, p in pieces(text)) for text in (ours, kicads))
    return a - b, b - a


def compare(name, ours, kicads, before="", again=""):
    """Says where the first difference is. `again` is what KiCad makes of `before` without an edit."""
    (only_a, only_b), (was, now) = differences(ours, kicads), differences(before, again)
    only_a, only_b = only_a - was, only_b - now
    if not only_a and not only_b:
        return
    n, mine = next(((n, p) for n, p in pieces(ours) if p in only_a), (len(ours.split("\n")), ()))
    # The same thing has the same id.
    own = lambda lines: next((line for line in lines if line.startswith("\t\t(uuid ")), lines[:1])
    theirs = next((p for p in only_b if own(p) == own(mine)), next(iter(only_b), ()))
    at = next((k for k, (x, y) in enumerate(zip(mine, theirs)) if x != y), min(len(mine), len(theirs)))
    line = lambda lines: repr(lines[at].strip()[:200]) if at < len(lines) else "nothing"
    raise Fault(f"{name}, line {n + at}, in {(mine or theirs)[0].strip()[:100]}\n    BoardView wrote  {line(mine)}\n    KiCad writes     {line(theirs)}")


def read(path):
    return path.read_bytes().decode("utf-8")


def run(*command):
    done = subprocess.run([str(c) for c in command], capture_output=True, text=True)
    if done.returncode:
        raise Fault(f"{' '.join(Path(str(c)).name for c in command[:4])} failed:\n{(done.stderr or done.stdout).strip()[-600:]}")


def kinds(folder, ending):
    return sorted(folder.rglob(f"*{ending}"))


def save_sheets(cli, folder):
    for path in kinds(folder, ".kicad_sch"):
        run(cli, "sch", "upgrade", "--force", path)


def netlist(cli, sheet, to):
    """The value and the id of each part, by its reference."""
    run(cli, "sch", "export", "netlist", "--format", "kicadxml", "-o", to, sheet)
    root = xml.parse(to).getroot()
    nets = {n.get("name"): sorted((x.get("ref"), x.get("pin")) for x in n.iter("node")) for n in root.iter("net")}
    parts = {c.get("ref"): (c.findtext("value"), c.findtext("tstamps").split(), len(c.findall("units/unit"))) for c in root.iter("comp")}
    return parts, nets


def listed(cli, sheet, to):
    """The sheets in KiCad's order, each with what is in its title block."""
    run(cli, "sch", "export", "netlist", "--format", "kicadxml", "-o", to, sheet)
    said = []
    for s in xml.parse(to).getroot().iter("sheet"):
        block = s.find("title_block")
        said.append((s.get("name"), {e.tag: e.text for e in block if e.text and e.tag != "source" and e.tag != "comment"} | {e.get("number"): e.get("value") for e in block.iter("comment") if e.get("value")}))
    return said


TOKEN = re.compile(r'"(?:[^"\\]|\\.)*"|[()]|[^\s()]+', re.S)
NUMBER = re.compile(r"-?[\d.]+")


def tree(text):
    """The brackets as lists, and what is in them as text."""
    stack = [[]]
    for token in TOKEN.findall(text):
        if token == "(":
            stack.append([])
        elif token == ")":
            done = stack.pop()
            stack[-1].append(done)
        else:
            stack[-1].append(token)
    return stack[0][0]


def lists(l):
    return [x for x in l if isinstance(x, list)]


def own_id(l):
    found = next((x[1] for x in lists(l) if x[0] in ("uuid", "id")), None)
    # That of a rule area is with its outline.
    return found or next((own_id(x) for x in lists(l) if x[0] == "polyline"), None)


def locked(l):
    return ["locked", "yes"] in l


def named(l):
    """What is in it by its name and id."""
    found = {}
    for x in lists(l):
        found.setdefault((x[0], own_id(x) or ""), []).append(x)
    return found


def pairs(ours, kicads):
    """What is in both, and what only one of them has, with nothing in the place of the other."""
    mine, theirs = named(ours), named(kicads)
    for key in mine.keys() | theirs.keys():
        a, b = mine.get(key, []), list(theirs.get(key, []))
        for x in a:
            # An id can be there more than once: pads that are alike have the same.
            same = next((n for n, y in enumerate(b) if near(x, y)), 0) if len(a) > 1 else 0
            yield key[0], x, b.pop(same) if b else None
        yield from ((key[0], None, y) for y in b)


def tuned_members(pieces):
    """The ids of the tracks whose length is tuned."""
    return {m for p in lists(pieces) if p[0] == "generated" for x in lists(p) if x[0] == "members" for m in x[1:]}


def near(a, b, name="", place=0):
    """Whether they are the same but for the last digit of a number."""
    if isinstance(a, list) != isinstance(b, list):
        return False
    if isinstance(a, list):
        if a and a[0] == "render_cache":
            # KiCad draws a text in a font of the system anew, from another point on.
            a, b = a[:3], b[:3]
        return len(a) == len(b) and all(near(x, y, a[0], n) for n, (x, y) in enumerate(zip(a, b)))
    if a == b:
        return True
    if not (NUMBER.fullmatch(a) and NUMBER.fullmatch(b)):
        return False
    off = abs(float(a) - float(b))
    if (name == "at" and place == 3) or name in ("angle", "render_cache"):
        return min(off % 360, -off % 360) < 2e-4
    # KiCad counts the middle of an arc anew, which in an older file has fewer digits.
    return off < (1e-4 if name == "mid" else 2.1e-6)


def written(x):
    text = lambda x: f"({' '.join(map(text, x))})" if isinstance(x, list) else x
    return repr(text(x)[:200]) if x else "nothing"


def pixels(png):
    """The size of a PNG, how many pixels it has for a metre, and each of them as red, green, blue and how much it covers. Nothing if
    it is packed in a way that nobody here writes."""
    at, fine, colours, clear, packed = 8, b"", b"", b"", b""
    while at < len(png):
        size, kind = struct.unpack(">I4s", png[at : at + 8])
        part = png[at + 8 : at + 8 + size]
        if kind == b"IHDR":
            wide, high, bits, colour, _, _, laced = struct.unpack(">IIBBBBB", part)
        fine, colours, clear = part[:4] if kind == b"pHYs" else fine, part if kind == b"PLTE" else colours, part if kind == b"tRNS" else clear
        packed += part if kind == b"IDAT" else b""
        at += size + 12
    if bits != 8 or laced:
        return None
    each = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}[colour]
    raw, row, above, rows = zlib.decompress(packed), wide * each, bytes(wide * each), []
    for y in range(high):
        how, line = raw[y * (row + 1)], bytearray(raw[y * (row + 1) + 1 : (y + 1) * (row + 1)])
        for x in range(row) if how else ():
            a, b, c = line[x - each] if x >= each else 0, above[x], above[x - each] if x >= each else 0
            guess = a + b - c
            paeth = min((abs(guess - a), 0, a), (abs(guess - b), 1, b), (abs(guess - c), 2, c))[2]
            line[x] = (line[x] + (0, a, b, (a + b) // 2, paeth)[how]) & 255
        above = bytes(line)
        rows.append(above)
    line = b"".join(rows)
    if colour == 3:
        line = b"".join(colours[3 * n : 3 * n + 3] + (clear[n : n + 1] or b"\xff") for n in line)
    elif colour != 6:
        line = b"".join((line[n : n + each - 1] * 3 + line[n + 1 : n + 2] if colour == 4 else line[n : n + each] * (3 // each) + b"\xff") for n in range(0, len(line), each))
    return wide, high, int.from_bytes(fine, "big") // 100, line


def pictures(text):
    """A board or a sheet with what its pictures look like, as KiCad packs them in another way."""

    def look(found):
        packed = base64.b64decode("".join(re.findall(r'"([^"]*)"', found[1])))
        seen = pixels(packed) if packed.startswith(b"\x89PNG") else None
        wide, high, fine, line = seen or (0, 0, 0, packed)
        return f'(data "{wide} x {high}, {fine}, {hashlib.md5(line).hexdigest()}")'

    return re.sub(r'\(data((?:\s*"[A-Za-z0-9+/=]*")+)\s*\)', look, text)


def without_side(tuned):
    """A tuned track, or a piece of one, without its layer: KiCad mirrors it and has it stay on its side."""
    return [x for x in tuned if x[0] != "layer"]


def without_merged(table):
    """A table without the cells that are merged. KiCad flips those so that one lies over the cell beside it, and BoardView doesn't."""
    merged = lambda cell: cell[0] == "table_cell" and any(x[0] == "span" and x[1:] != ["1", "1"] for x in lists(cell))
    return [x if not isinstance(x, list) or x[0] != "cells" else [c for c in x if not isinstance(c, list) or not merged(c)] for x in table]


def compare_turned(name, ours, kicads):
    """Says what the first difference is in what was turned or flipped."""
    along = tuned_members(tree(ours))
    for kind, a, b in pairs(tree(ours), tree(kicads)):
        # What has no id, such as the teardrop of a pad, wasn't turned.
        if not own_id(a or b) or kind in NOT_TURNED or (a and b and near(a, b)):
            continue
        less = (without_merged if kind == "table" else without_side if kind == "generated" or own_id(a or b) in along else None) if "flipped" in name else None
        if less and a and b and near(less(a), less(b)):
            continue
        own = own_id(a or b)
        if a and b and kind in ("footprint", "zone", "dimension", "table"):
            plain = lambda x: without_merged(x) if x and x[0] == "table" and "flipped" in name else x
            a, b = next(((x, y) for x, y in ((plain(x), plain(y)) for _, x, y in pairs(a, b)) if not (x and y and near(x, y))), (None, None))
            if not a and not b:
                continue
        if a and b:
            differ = next((n for n, (x, y) in enumerate(zip(a, b)) if not near(x, y, a[0], n)), 0)
            a, b = (x[:1] + x[differ:] for x in (a, b))
        raise Fault(f"{name}, in {kind} {own}\n    BoardView wrote  {written(a)}\n    KiCad writes     {written(b)}")


def edit_in_kicad(path, edits):
    import pcbnew

    place = lambda mm: pcbnew.VECTOR2I(*(round(v * 1e6) for v in mm))
    board = pcbnew.LoadBoard(str(path))
    footprints = {f.m_Uuid.AsString(): f for f in board.GetFootprints()}
    there = footprints | {i.m_Uuid.AsString(): i for all in (board.GetTracks(), board.Zones(), board.GetDrawings()) for i in all}
    # Tracks with a tuned length have no list of their own in Python.
    tuned = [p for p in lists(tree(read(path))) if p[0] == "generated"]
    there |= {i: board.ResolveItem(pcbnew.KIID(i), True) for i in (own_id(p).strip('"') for p in tuned)}
    # KiCad takes the track along itself.
    along = {m.strip('"') for m in tuned_members(tuned)}
    for edit in edits:
        for footprint in (footprints[i] for i in edit.get("ids", []) if i in footprints):
            footprint.SetValue(edit["value"])
        for act in edit.get("acts", []) if edit.get("file") == path.name else []:
            for i in act.get("remove", {}).get("ids", []):
                board.Delete(there[i])
            for i, step in ((i, step) for i in act.get("place", {}).get("ids", []) if i not in along for step in act["place"]["steps"]):
                if "move" in step:
                    there[i].Move(place(step["move"]))
                elif "turn" in step:
                    there[i].Rotate(place(step["turn"]["about"]), pcbnew.EDA_ANGLE(step["turn"]["by"], pcbnew.DEGREES_T))
                else:
                    there[i].Flip(place(step["mirror"]["about"]), pcbnew.FLIP_DIRECTION_LEFT_RIGHT)
    pcbnew.SaveBoard(str(path), board, True)


def choose(path, parts):
    """Edits to a few parts, the same ones each time."""
    import pcbnew

    footprints = sorted(pcbnew.LoadBoard(str(path)).GetFootprints(), key=lambda f: f.m_Uuid.AsString()) if path else []
    edits, used = [], set()
    # A part with several units has several symbols, which the netlist doesn't tell apart.
    single = {ref: ids[0] for ref, (_, ids, units) in sorted(parts.items()) if len(ids) == 1 and units < 2}
    for ref, own in single.items():
        if own in used or len(used) == len(VALUES):
            continue
        # A sheet that is used twice has one symbol for two parts.
        refs = [r for r, i in single.items() if i == own]
        ids = [own] + [f.m_Uuid.AsString() for f in footprints if f.GetReference() in refs]
        edits.append({"ids": ids, "field": "Value", "value": VALUES[len(used)]})
        used.add(own)
    if not edits:
        edits = [{"ids": [f.m_Uuid.AsString()], "field": "Value", "value": v} for f, v in zip(footprints, VALUES)]
    if not path:
        return edits
    # One of them with something in it whose place is that on the board, if there is one.
    special = [f for f in footprints if list(f.Zones()) or any("DIM" in type(g).__name__ for g in f.GraphicalItems())]
    free = [f for f in special[:1] + footprints[:: max(1, len(footprints) // len(MOVES))] if not f.IsLocked()]
    moved = {f.m_Uuid.AsString(): by for f, by in zip(free, MOVES)}
    acts = [{"place": {"ids": [i], "steps": [{"move": [v / 1e6 for v in by]}]}} for i, by in moved.items()]
    pieces = [p for p in lists(tree(read(path))) if own_id(p) and not locked(p)]
    last = [next((i for i in (own_id(p).strip('"') for p in reversed(pieces) if p[0] == kind) if i not in moved), None) for kind in ("footprint", "segment", "zone", "gr_line")]
    acts.append({"remove": {"ids": [i for i in last if i]}})
    return edits + [{"file": path.name, "acts": acts}]


# These stay, or are about everything.
NOT_TURNED = ("general", "setup", "layers", "net", "group", "title_block", "embedded_files")


def judge_turned(program, board, work):
    """Everything on the board turned and flipped."""
    # What is locked would stay, and then lie on other things.
    free = work / "free" / board.name
    free.parent.mkdir()
    free.write_bytes(re.sub(r"\s*\(locked yes\)", "", read(board)).encode())
    for how, step in TURNS.items():
        ours, kicads = (work / f"{who} {how}" for who in ("ours", "kicads"))
        for folder in (ours, kicads):
            folder.mkdir()
            shutil.copyfile(free, folder / board.name)
        pieces = [p for p in lists(tree(read(free))) if p[0] not in NOT_TURNED and own_id(p)]
        edits = [{"file": board.name, "acts": [{"place": {"ids": [own_id(p).strip('"') for p in pieces], "steps": [step]}}]}]
        (work / "turn.json").write_text(json.dumps(edits), encoding="utf-8")
        run(program, ours, work / "turn.json")
        edit_in_kicad(kicads / board.name, edits)
        compare_turned(f"{board.name} {how}", *(pictures(read(who / board.name)) for who in (ours, kicads)))


def judge_sheets(program, cli, base, sheet, nets, work):
    """Everything on the sheets turned, mirrored and moved."""
    ours, edits = work / "ours turned", []
    shutil.copytree(base, ours)
    for path in kinds(ours, ".kicad_sch"):
        ids = [own_id(p).strip('"') for p in lists(tree(read(path))) if p[0] not in NOT_ON_SHEET and own_id(p) and lists(p) and not locked(p)]
        edits += [{"file": str(path.relative_to(ours)), "acts": [{"place": {"ids": ids, "steps": ON_SHEET}}]}] if ids else []
    (work / "turn.json").write_text(json.dumps(edits), encoding="utf-8")
    run(program, ours, work / "turn.json")
    now = netlist(cli, ours / sheet.name, work / "turned.xml")[1]
    if sorted(now.values()) != sorted(nets.values()):
        raise Fault("KiCad's netlist has other nets once everything is turned")
    before = {p: read(p) for p in kinds(ours, ".kicad_sch")}
    save_sheets(cli, ours)
    for path, text in before.items():
        compare(f"{path.relative_to(ours)} turned", text, read(path))


def as_kicads(text, board=False):
    """KiCad puts its own name there. Its schematic editor says this about fonts in the first sheet, and kicad-cli never does."""
    text = text.replace('(generator "boardview")', f'(generator "{"pcbnew" if board else "eeschema"}")', 1)
    return text if board else text.replace("\t(embedded_fonts no)\n", "")


# Some of KiCad's own examples have two thousand parts. Placing each by itself would take longer than all the rest.
MOST_ANEW = 400


def is_small(project):
    return sum(path.read_text(encoding="utf-8", errors="replace").count("(lib_id ") for path in kinds(project.parent, ".kicad_sch")) <= MOST_ANEW


def judge_anew(program, cli, project):
    """The schematic made again from nothing. The parts have to be the same, and the nets."""
    with tempfile.TemporaryDirectory(prefix="boardview-referee-") as work:
        work = Path(work)
        base, ours = work / "base", work / "ours"
        for path in project.parent.rglob("*"):
            if path.is_file() and (path.suffix in FILES or path.name.endswith("-lib-table") or path.suffix == ".kicad_sym"):
                to = base / path.relative_to(project.parent)
                to.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(path, to)
        # What it changes in a sheet from an older KiCad settles the second time.
        save_sheets(cli, base)
        save_sheets(cli, base)
        ours.mkdir()
        run(program, "--anew", base / project.name, ours)
        (parts, nets), (now, now_nets) = (netlist(cli, folder / project.with_suffix(".kicad_sch").name, work / f"{folder.name}.xml") for folder in (base, ours))
        # Everything has an id of its own.
        known = lambda all: {ref: (value, units) for ref, (value, _, units) in all.items()}
        if known(parts) != known(now):
            raise Fault(f"KiCad's netlist has other parts once it is made again: {sorted(known(parts).items() ^ known(now).items())[:6]}")
        if nets != now_nets:
            raise Fault(f"KiCad's netlist has other nets once it is made again: {[n for n in {**nets, **now_nets} if nets.get(n) != now_nets.get(n)][:6]}")
        before = {p: read(p) for p in kinds(ours, ".kicad_sch")}
        save_sheets(cli, ours)
        for path, text in before.items():
            compare(path.relative_to(ours), as_kicads(text), as_kicads(read(path)))
        return f"{len(parts)} parts on {len(before)} sheet{'s' * (len(before) != 1)} made again from nothing have the same {len(nets)} nets"


def judge_wires(program, cli, folder):
    """Wires that scripts/wires.mjs drew, dragged and deleted, and labels that it placed. After each step KiCad has the same
    pins connected as the page, and an example with all of its wires and labels put there again has the nets that it had."""
    states = sorted(p.parent for p in Path(folder).rglob("connected.json"))
    if not states:
        raise Fault(f"There is nothing to judge in {folder}")

    def judge(state):
        said = json.loads((state / "connected.json").read_text(encoding="utf-8"))
        with tempfile.TemporaryDirectory(prefix="boardview-referee-") as work:
            _, nets = netlist(cli, state / said["sheet"], Path(work) / "nets.xml")
            if "as" in said:
                _, before = netlist(cli, state / said["as"] / said["sheet"], Path(work) / "before.xml")
                return None if nets == before else f"{state.parent.name}, {said['did']}: the nets were {before}, and are {nets}"
        ours, kicads = ({tuple(sorted(pins)) for pins in all} for all in (said["pins"], [[f"{ref}.{pin}" for ref, pin in net] for net in nets.values()]))
        if ours != kicads:
            return f"{state.parent.name}/{state.name}, {said['did']}: the page has {sorted(ours - kicads)} connected, and KiCad {sorted(kicads - ours)}"
        # What KiCad's demos for a pull request don't have: a bus. Its nets and their names.
        if "nets" in said:
            judge_nets(program, cli, (state / said["sheet"]).with_suffix(".kicad_pro"))

    with ThreadPoolExecutor(os.cpu_count()) as pool:
        wrong = [w for w in pool.map(judge, states) if w]
    if wrong:
        raise Fault(f"{len(wrong)} of {len(states)} states are connected in another way:\n  " + "\n  ".join(wrong[:12]))
    return f"in each of {len(states)} states with wires that were drawn, dragged and deleted and labels that were placed, the same pins are connected"


# How many nets of a project get another name, at most. Large ones take long.
RENAMED, MANY, RENAMED_OF_MANY = 24, 1000, 6


def judge_nets(program, cli, project):
    """Our nets have the pins and the names of KiCad's, and after others got new names too."""
    with tempfile.TemporaryDirectory(prefix="boardview-referee-") as work:
        home = Path(work) / "it"
        shutil.copytree(project.parent, home)
        settings, sheet = home / project.name, home / f"{project.stem}.kicad_sch"

        def does(*what):
            done = subprocess.run([program, *what], capture_output=True, text=True, encoding="utf-8")
            if done.returncode:
                raise Fault(f"{what[0]} {project.name} failed: {done.stderr.strip()[-600:]}")
            return json.loads(done.stdout)

        def kicads():
            return {name: pins for name, pins in netlist(cli, sheet, Path(work) / "nets.xml")[1].items() if pins}

        def same(when, ours, kicads):
            # The names of ours are as they are on a board.
            ours = {name.replace("{slash}", "/"): sorted(map(tuple, pins)) for name, pins in ours}
            if ours != kicads:
                other = [f"{name}: ours {ours.get(name)}, KiCad's {kicads.get(name)}" for name in sorted(ours.keys() | kicads.keys()) if ours.get(name) != kicads.get(name)]
                raise Fault(f"{len(other)} nets of {project.name} are others {when}:\n  " + "\n  ".join(other[:8]))

        was, board = kicads(), settings.with_suffix(".kicad_pcb")
        same("as it is", does("--nets", settings), was)
        # Only what this version of KiCad has saved can be changed.
        save_sheets(cli, home)
        if board.exists():
            run(cli, "pcb", "upgrade", "--force", board)
        before = {p: read(p) for p in (*kinds(home, ".kicad_sch"), board) if p.exists()}
        was = kicads()
        same("saved by KiCad 10", does("--nets", settings), was)
        said = does("--rename", settings, str(RENAMED if len(was) < MANY else RENAMED_OF_MANY))
        now = was
        for names in said["names"]:
            names = {a.replace("{slash}", "/"): b.replace("{slash}", "/") for a, b in names}
            now = {names.get(name, name): pins for name, pins in now.items()}
        new = kicads()
        same("with other names", does("--nets", settings), new)
        if new != now:
            raise Fault(f"Another name for a net changed what is connected in {project.name}")
        # What was written is as KiCad writes it.
        for path, text in before.items():
            if (ours := read(path)) != text:
                saved = []
                # An old sheet can have something that KiCad leaves out only when it saves it once more.
                for it in (ours, text):
                    path.write_bytes(it.encode())
                    run(cli, "pcb" if path == board else "sch", "upgrade", "--force", path)
                    saved.append(read(path))
                compare(f"{path.name} with other names", ours, saved[0], text, saved[1])
        others = Counter(why for _, why in said["not"])
        # Labels of every kind in the place of every other one.
        changed, new = does("--labels", settings)
        ours = read(sheet)
        run(cli, "sch", "upgrade", "--force", sheet)
        compare(f"{sheet.name} with other labels", ours, read(sheet))
        same("with other labels", does("--nets", settings), kicads())
        return f"{len(was)} nets are KiCad's, {said['count'][0]} got other names, {said['count'][1]} buses too, {changed} labels are of another kind and {new} new" + "".join(f"; {n} not: {why}" for why, n in others.most_common(3))


# What is in title blocks and on papers, with what has to be written in a special way.
PAGES = [
    ({"name": "A3"}, [["title", 'A "lamp" \\ (made up)'], ["date", "2026-02-03"], ["rev", "A"], ["company", "Lämp & Co"], ["1", "one"], ["4", "four"], ["9", "nine"]]),
    ({"name": "A5", "portrait": True}, [["rev", "B"], ["2", "two"]]),
    ({"name": "User", "size": [300.5, 200.25]}, [["title", "x" * 120]]),
    ({"name": "USLetter"}, []),
]


def judge_project(program, cli, project=None):
    """A new project, or one that is there, with more sheets and other pages."""
    import pcbnew

    with tempfile.TemporaryDirectory(prefix="boardview-referee-") as work:
        work = Path(work)
        home = work / "it"
        home.mkdir()
        settings, steps = home / (project.name if project else "new lamp.kicad_pro"), work / "steps.json"

        def does(*all):
            steps.write_text(json.dumps(all), encoding="utf-8")
            done = subprocess.run([program, "--project", settings, steps], capture_output=True, text=True)
            if done.returncode:
                raise Fault(f"{all} failed: {done.stderr.strip()[-600:]}")
            return json.loads(done.stdout)

        def same(what):
            """KiCad saves all of it again, and nothing changes."""
            before = {p: read(p) for p in sorted(home.iterdir()) if p.suffix in (".kicad_pro", ".kicad_sch", ".kicad_pcb")}
            save_sheets(cli, home)
            if board.exists():
                edit_in_kicad(board, [])
            for path, text in before.items():
                if path.suffix == ".kicad_pro" and json.loads(text) != json.loads(read(path)):
                    raise Fault(f"KiCad changed the settings of {what}")
                compare(f"{path.name} of {what}", *(as_kicads(t, path == board) for t in (text, read(path))))

        # kicad-cli finds the settings by the name of the sheet that it is given.
        board, sheet = (settings.with_suffix(e) for e in (".kicad_pcb", ".kicad_sch"))
        nets = []
        if project:
            for path in project.parent.rglob("*"):
                if path.is_file() and path.suffix in FILES:
                    to = home / path.relative_to(project.parent)
                    to.parent.mkdir(parents=True, exist_ok=True)
                    shutil.copyfile(path, to)
            save_sheets(cli, home)
            save_sheets(cli, home)
            if board.exists():
                edit_in_kicad(board, [])
            nets = sorted(netlist(cli, sheet, work / "was.xml")[1].values())
        else:
            does()
            same("a new project")
        now = does({"add": ["Power (5 V)", "power.kicad_sch"]}, {"add": ["Logic", "logic.kicad_sch"]})
        now = does({"move": [len(now) - 1, 0]}, {"rename": [0, "First"]})
        files = list(dict.fromkeys(s["file"] for s in now))
        pages = [{"file": f, "paper": p, "title": t} for f, (p, t) in zip(files, PAGES)]
        now = does({"pages": pages})
        said = listed(cli, sheet, work / "now.xml")
        if [n.rstrip("/").split("/")[-1] for n, _ in said] != [s["name"] for s in now]:
            raise Fault(f"KiCad lists the sheets {[n for n, _ in said]}, and BoardView {[s['name'] for s in now]}")
        titles = {p["file"]: dict(p["title"]) for p in pages}
        for shown, (name, title) in zip(now, said):
            if shown["file"] in titles and not titles[shown["file"]].items() <= title.items():
                raise Fault(f"KiCad says that the title of {name} is {title}, not {titles[shown['file']]}")
        if project and sorted(netlist(cli, sheet, work / "nets.xml")[1].values()) != nets:
            raise Fault("KiCad's netlist has other connections once there are more sheets")
        same("a project with more sheets")
        if board.exists():
            for paper, title in PAGES:
                ours, kicads = work / "ours.kicad_pcb", read(board)
                does({"pages": [{"file": board.name, "paper": paper, "title": title}]})
                shutil.copyfile(board, ours)
                # Python has no way to KiCad's papers: it reads this, and would write a name that it doesn't know as another.
                said = f'(paper "{paper["name"]}"' + "".join(f" {v:g}" for v in paper.get("size", [])) + " portrait" * paper.get("portrait", False) + ")"
                board.write_bytes(re.sub(r"\(paper [^)]*\)", said, kicads, count=1).encode("utf-8"))
                theirs = pcbnew.LoadBoard(str(board))
                block = theirs.GetTitleBlock()
                for field, text in title:
                    block.SetComment(int(field) - 1, text) if field.isdigit() else getattr(block, {"title": "SetTitle", "date": "SetDate", "rev": "SetRevision", "company": "SetCompany"}[field])(text)
                theirs.SetTitleBlock(block)
                pcbnew.SaveBoard(str(board), theirs, True)
                compare(f"{board.name} on {paper['name']}", read(ours), read(board))
        now = does({"remove": 0})
        said = [n.rstrip("/").split("/")[-1] for n, _ in listed(cli, sheet, work / "left.xml")]
        # With only one that is on no other, KiCad's netlist calls that "/".
        if (said[1:] if said[0] == "" else said) != [s["name"] for s in now][said[0] == "":]:
            raise Fault(f"KiCad lists the sheets {said}, and BoardView {[s['name'] for s in now]}")
        same("a project with one sheet less")
        return f"{len(now)} sheets with their pages, as KiCad has them"


def judge_fields(program, cli, base, board, sheet, parts, nets, work):
    """A new field and other references. KiCad keeps them as they are, and has them in the netlist."""
    import pcbnew

    ours = work / "ours with fields"
    shutil.copytree(base, ours)
    footprints = [(f.m_Uuid.AsString(), f.GetReference()) for f in pcbnew.LoadBoard(str(board)).GetFootprints()] if board.exists() else []
    free = lambda ref: re.sub(r"\d+$", "", ref) + "9" + re.sub(r"^\D*", "", ref).zfill(5)
    # The others of a symbol on a sheet that is used twice get the field too.
    known = [ref for ref in parts if re.fullmatch(r"[A-Za-z]+\d+", ref)] if parts else [r for _, r in footprints if r and not re.match(r"\d|.*[\s*]", r)]
    chosen = sorted(set(known))[:: max(1, len(set(known)) // 5)]
    ids = [i for ref in chosen for i in parts.get(ref, (0, []))[1]] + [i for i, ref in footprints if ref in chosen]
    if not ids:
        return
    value = 'RC0603 "1 %"'
    edits = [{"ids": ids, "field": "Order number", "value": value}] + [{"was": ref, "reference": free(ref)} for ref in chosen]
    (work / "fields.json").write_text(json.dumps(edits), encoding="utf-8")
    run(program, ours, work / "fields.json")
    if board.exists():
        text = read(ours / board.name)
        edit_in_kicad(ours / board.name, [])
        try:
            compare(f"{board.name} with fields", text, read(ours / board.name))
        except Fault:
            before = read(board)
            edit_in_kicad(board, [])
            compare(f"{board.name} with fields", text, read(ours / board.name), before, read(board))
        there = {f.GetReference(): f for f in pcbnew.LoadBoard(str(ours / board.name)).GetFootprints()}
        for ref in {ref for _, ref in footprints} & set(chosen):
            if free(ref) not in there or not there[free(ref)].HasField("Order number") or there[free(ref)].GetFieldText("Order number") != value:
                raise Fault(f"KiCad doesn't find {free(ref)} with its new field on the board")
    if parts:
        called = {ref: free(ref) if ref in chosen else ref for ref in parts}
        now, now_nets = netlist(cli, ours / sheet.name, work / "fields.xml")
        # A net without a name gets it from a pin, so only what is on it counts.
        ends = lambda nets, called={}: sorted(sorted((called.get(ref, ref), pin) for ref, pin in net) for net in nets.values())
        if sorted(now) != sorted(called.values()) or ends(now_nets) != ends(nets, called):
            raise Fault("KiCad's netlist has other parts or nets once some have another reference")
        fields = {c.get("ref"): {f.get("name"): f.text for f in c.iter("field")} for c in xml.parse(work / "fields.xml").getroot().iter("comp")}
        missing = [ref for ref in chosen if fields[called[ref]].get("Order number") != value]
        if missing:
            raise Fault(f"KiCad's netlist doesn't have the new field of {missing[0]}")
        before = {p: read(p) for p in kinds(ours, ".kicad_sch")}
        save_sheets(cli, ours)
        for path, text in before.items():
            compare(f"{path.relative_to(ours)} with fields", text, read(path))


def without_ids(text):
    """What is in a file, in any order and without the ids."""
    plain = lambda x: f"({' '.join(plain(y) for y in x if not (isinstance(y, list) and y[0] in ('uuid', 'members')))})" if isinstance(x, list) else x
    return sorted(plain(x) for x in lists(tree(text)) if x[0] not in ("lib_symbols", "uuid"))


def judge_pasted(program, cli, base, board, sheet, parts, nets, work):
    """Everything cut and pasted. Only its ids are others then, and KiCad can read what is on the clipboard."""
    import pcbnew

    ours, clipboard = work / "ours pasted", work / "clipboard.txt"
    shutil.copytree(base, ours)
    files = [ours / board.name] * board.exists() + (kinds(ours, ".kicad_sch") if parts else [])
    (work / "paste.json").write_text(json.dumps([{"file": str(p.relative_to(ours)), "project": board.stem, "again": str(clipboard) + p.suffix} for p in files]), encoding="utf-8")
    run(program, ours, work / "paste.json")
    if board.exists():
        pasted = read(ours / board.name)
        edit_in_kicad(ours / board.name, [])
        for what, a, b in (("KiCad saves", pasted, read(ours / board.name)), ("was there before", read(ours / board.name), read(board))):
            a, b = without_ids(a), without_ids(b)
            if a != b:
                one = next((x for x in a if x not in b), "nothing"), next((x for x in b if x not in a), "nothing")
                start = next((n for n, (x, y) in enumerate(zip(*one)) if x != y), 0)
                raise Fault(f"{board.name} is another than what {what}, once everything was cut and pasted\n    {one[0][:60]} … {one[0][max(0, start - 60):][:200]}\n    {one[1][:60]} … {one[1][max(0, start - 60):][:200]}")
        text = (work / (clipboard.name + board.suffix)).read_text(encoding="utf-8")
        item, count = pcbnew.PCB_IO_KICAD_SEXPR().Parse(text), len(re.findall(r"^\t?\(footprint", text, re.M))
        found = len(item.Cast().GetFootprints()) if text.startswith("(kicad_pcb") else 1
        if not item or found != count:
            raise Fault(f"KiCad finds {found} footprints on the clipboard, not {count}")
    if parts:
        now, now_nets = netlist(cli, ours / sheet.name, work / "pasted.xml")
        plain = lambda parts: {ref: (value, units) for ref, (value, _, units) in parts.items()}
        if plain(now) != plain(parts) or now_nets != nets:
            raise Fault("KiCad's netlist has other parts or nets once everything was cut and pasted")
        before = {p: read(p) for p in kinds(ours, ".kicad_sch")}
        save_sheets(cli, ours)
        for path, text in before.items():
            compare(f"{path.relative_to(ours)} pasted", text, read(path))


def judge(program, cli, project, mistake=False):
    with tempfile.TemporaryDirectory(prefix="boardview-referee-") as work:
        work = Path(work)
        base, ours, kicads = work / "base", work / "ours", work / "kicads"
        for path in project.parent.rglob("*"):
            if path.is_file() and (path.suffix in FILES or path.name.endswith("-lib-table")):
                to = base / path.relative_to(project.parent)
                to.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(path, to)
        # What it changes in a sheet from an older KiCad settles the second time.
        save_sheets(cli, base)
        save_sheets(cli, base)
        board, sheet = (base / project.with_suffix(e).name for e in (".kicad_pcb", ".kicad_sch"))
        if board.exists():
            # kicad-cli leaves out the variables of the project, so it isn't the one to save this.
            edit_in_kicad(board, [])
        parts, nets = netlist(cli, sheet, work / "base.xml") if sheet.exists() else ({}, {})
        edits = choose(board if board.exists() else None, parts)
        if not edits:
            raise Fault("there is nothing in it to edit")
        (work / "edits.json").write_text(json.dumps(edits), encoding="utf-8")
        shutil.copytree(base, ours)
        shutil.copytree(base, kicads)
        run(program, ours, work / "edits.json", *(["--mistake"] if mistake else []))
        said = f"{sum(len(e.get('acts', [e])) for e in edits)} edits"
        if board.exists():
            edit_in_kicad(kicads / board.name, edits)
            texts = read(ours / board.name), read(kicads / board.name)
            try:
                compare(board.name, *texts)
            except Fault:
                before = read(board)
                edit_in_kicad(board, [])
                compare(board.name, *texts, before, read(board))
            if not mistake:
                judge_turned(program, base / board.name, work)
            said += ", the board is the same, also turned and flipped"
        if not mistake:
            judge_fields(program, cli, base, base / board.name, sheet, parts, nets, work)
            judge_pasted(program, cli, base, base / board.name, sheet, parts, nets, work)
        if parts:
            before = {p: read(p) for p in kinds(ours, ".kicad_sch")}
            now, now_nets = netlist(cli, ours / sheet.name, work / "ours.xml")
            values = {i: e["value"] for e in edits if "ids" in e for i in e["ids"]}
            for ref, (value, ids, _) in parts.items():
                wanted = next((values[i] for i in ids if i in values), value)
                if now.get(ref, ("nothing",))[0] != wanted:
                    raise Fault(f"KiCad's netlist has {now.get(ref, ('nothing',))[0]!r} as the value of {ref}, not {wanted!r}")
            if now.keys() != parts.keys() or now_nets != nets:
                raise Fault("KiCad's netlist has other parts or nets than before")
            save_sheets(cli, ours)
            for path, text in before.items():
                compare(path.relative_to(ours), text, read(path))
            judge_sheets(program, cli, base, sheet, nets, work)
            said += f", {len(before)} sheet{'s' * (len(before) != 1)} and {len(parts)} parts in the netlist too"
        return said


# Where KiCad has its libraries, on each system.
INSTALLED = ("/usr/share/kicad", "/Applications/KiCad/KiCad.app/Contents/SharedSupport", "C:/Program Files/KiCad/10.0/share/kicad")


def compare_part(ours, kicads):
    """A footprint with what KiCad makes of it, in any order. Which layers there are is up to the board."""
    for kind, a, b in pairs(ours, kicads):
        a, b = ([["members", *sorted(x[1:])] if x[0] == "members" else x for x in l or [] if not isinstance(x, list) or x[0] not in ("layer", "layers", "padstack")] for l in (a, b))
        if not near(a, b):
            raise Fault(f"{ours[1]}, in {kind} {own_id(a or b)}\n    BoardView wrote  {written(a)}\n    KiCad writes     {written(b)}")


def libraries(folders):
    """The libraries in the folders, with the names of what is in each. BoardView places nothing from one of an older KiCad."""
    def now(path, version):
        with open(path, encoding="utf-8") as file:
            return f"(version {version})" in file.read(300)

    symbols = [(p, re.findall(r'^\t\(symbol "((?:[^"\\]|\\.)*)"', read(p), re.M)) for folder in folders for p in kinds(Path(folder), ".kicad_sym") if now(p, 20251024)]
    return symbols, [(p, sorted(f.stem for f in p.glob("*.kicad_mod") if now(f, 20260206))) for folder in folders for p in kinds(Path(folder), ".pretty")]


def judge_parts(program, cli, folders, most):
    """Parts of each library, next to each other. KiCad compares them with the library, and saves them."""
    import pcbnew

    said = []
    with tempfile.TemporaryDirectory(prefix="boardview-referee-") as work:
        work = Path(work)
        (work / "parts.kicad_pro").write_text("{}")
        (work / "parts.kicad_sch").write_text('(kicad_sch\n\t(version 20260306)\n\t(generator "eeschema")\n\t(uuid "b0a2d71e-0000-4000-9000-000000000001")\n\t(paper "A0")\n\t(lib_symbols)\n)\n')
        pcbnew.SaveBoard(str(work / "parts.kicad_pcb"), pcbnew.BOARD(), True)
        save_sheets(cli, work)
        edits = []
        for kind, file, all in zip(("sym", "fp"), ("parts.kicad_sch", "parts.kicad_pcb"), libraries(folders)):
            every = max(1, sum(len(names) for _, names in all) // most)
            picked = [(path, names[:: min(every, max(1, len(names)))]) for path, names in all]
            across = int(sum(len(names) for _, names in picked) ** 0.5) + 1
            # KiCad can't count further than two metres on a board.
            apart = 127 if kind == "sym" else min(100, 2000 // across)
            chosen = [(str(path), name) for path, names in picked for name in names]
            if chosen:
                edits.append({"file": file, "project": "parts", "place": [(*part, n % across * apart, n // across * apart) for n, part in enumerate(chosen)]})
            rows = "".join(f'\t(lib (name "{p.stem}") (type "KiCad") (uri "{p.resolve().as_posix()}") (options "") (descr ""))\n' for p, _ in all)
            (work / f"{kind}-lib-table").write_text(f"({kind}_lib_table\n\t(version 7)\n{rows})\n", encoding="utf-8")
            said.append(f"{len(chosen)} {'symbols' if kind == 'sym' else 'footprints'}")
        (work / "parts.json").write_text(json.dumps(edits), encoding="utf-8")
        run(program, work, work / "parts.json")
        for what, file in (("erc", "sch"), ("drc", "pcb")):
            to = work / f"{what}.json"
            run(cli, file, what, "--severity-all", "--format", "json", "-o", to, work / f"parts.kicad_{file}")
            found = json.loads(read(to))
            all = found.get("violations", []) + [v for s in found.get("sheets", []) for v in s["violations"]]
            wrong = [v for v in all if v["type"].startswith(("lib_symbol", "lib_footprint"))]
            if wrong:
                raise Fault(f"KiCad finds {len(wrong)} parts that differ from their library: " + "; ".join(v["description"] for v in wrong[:8]))
        before = {end: read(work / f"parts.{end}") for end in ("kicad_sch", "kicad_pcb")}
        save_sheets(cli, work)
        edit_in_kicad(work / "parts.kicad_pcb", [])
        compare("parts.kicad_sch", before["kicad_sch"], read(work / "parts.kicad_sch"))
        for kind, a, b in pairs(*(tree(t) for t in (before["kicad_pcb"], read(work / "parts.kicad_pcb")))):
            if kind == "footprint":
                compare_part(a, b)
    return " and ".join(said) + " are those of their libraries"


def judge_symbols(program, cli, folders, most):
    """Symbols of each library that were changed as in the editor, and a chip from a table of its pins. KiCad saves them."""
    def without_generator(text):
        return re.sub(r"^\t\(generator.*\n", "", text, flags=re.M)

    def each(path, names, work):
        if not names:
            return 0
        ours, kicads = (work / f"{path.stem}.{who}.kicad_sym" for who in ("ours", "kicads"))
        every = max(1, min(len(names), total // most))
        run(program, "--symbols", path, ours, every)
        run(cli, "sym", "upgrade", "--force", "-o", kicads, ours)
        compare(path.name, without_generator(read(ours)), without_generator(read(kicads)))
        return len(names[::every]) + 1

    all = libraries(folders)[0]
    total = sum(len(names) for _, names in all)
    with tempfile.TemporaryDirectory(prefix="boardview-referee-") as work, ThreadPoolExecutor(os.cpu_count()) as pool:
        count = sum(pool.map(lambda a: each(*a, Path(work)), all))
    return f"{count} symbols are as KiCad saves them"


def judge_footprints(program, cli, folders, most):
    """Footprints of each library that were changed as in the editor, which KiCad saves, and some from measurements, which it checks."""
    import pcbnew

    def without_generator(text):
        return re.sub(r"^\t\(generator.*\n", "", text, flags=re.M)

    def sorted_lists(text):
        return "".join(sorted(re.findall(r"^\t\(.*?(?:\)|^\t\))\n", text, flags=re.M | re.S)))

    def each(path, names, work):
        if not names:
            return 0, 0
        # Many of KiCad's own were written by another program. What KiCad makes of them is what is changed.
        first, ours, kicads = (work / who / path.name for who in ("first", "ours", "kicads"))
        every = max(1, min(len(names), total // most))
        some = work / "some" / path.name
        some.mkdir()
        for file in sorted(path.glob("*.kicad_mod"))[::every]:
            (some / file.name).symlink_to(file.resolve())
        run(cli, "fp", "upgrade", "--force", "-o", first, some)
        run(program, "--footprints", first, ours, 1)
        run(cli, "fp", "upgrade", "--force", "-o", kicads, ours)
        files, other = sorted(ours.glob("*.kicad_mod")), 0
        for file in files:
            mine, its = (without_generator(read(f)) for f in (file, kicads / file.name))
            if mine != its and sorted_lists(mine) == sorted_lists(its):
                other += 1
                continue
            compare(f"{path.stem}/{file.name}", mine, its)
        return len(files), other

    all = libraries(folders)[1]
    total = sum(len(names) for _, names in all)
    with tempfile.TemporaryDirectory(prefix="boardview-referee-") as work, ThreadPoolExecutor(os.cpu_count()) as pool:
        work = Path(work)
        for who in ("some", "first", "ours", "kicads"):
            (work / who).mkdir()
        count, other = map(sum, zip(*pool.map(lambda a: each(*a, work), all)))
        # Of two things in the same place KiCad has one or the other first. Of anything else the order is known.
        if other > count / 50:
            raise Fault(f"{other} of {count} footprints are in another order than KiCad saves them")
        run(program, "--packages", work / "made.pretty")
        board, x = pcbnew.BOARD(), 0
        names = sorted(f.stem for f in (work / "made.pretty").glob("*.kicad_mod"))
        for n, name in enumerate(names):
            footprint = pcbnew.FootprintLoad(str(work / "made.pretty"), name)
            footprint.SetFPIDAsString(f"made:{name}")
            footprint.SetReference(f"U{n + 1}")
            footprint.SetPosition(pcbnew.VECTOR2I_MM(50 + n * 20, 50))
            board.Add(footprint)
        edge = pcbnew.PCB_SHAPE(board, pcbnew.SHAPE_T_RECT)
        edge.SetStart(pcbnew.VECTOR2I_MM(30, 30)), edge.SetEnd(pcbnew.VECTOR2I_MM(50 + len(names) * 20, 80)), edge.SetLayer(pcbnew.Edge_Cuts)
        board.Add(edge)
        pcbnew.SaveBoard(str(work / "made.kicad_pcb"), board)
        (work / "made.kicad_pro").write_text("{}")
        (work / "fp-lib-table").write_text('(fp_lib_table\n\t(version 7)\n\t(lib (name "made") (type "KiCad") (uri "${KIPRJMOD}/made.pretty") (options "") (descr ""))\n)\n')
        run(cli, "pcb", "drc", "--severity-all", "--format", "json", "-o", work / "drc.json", work / "made.kicad_pcb")
        wrong = json.loads(read(work / "drc.json"))["violations"]
        if wrong:
            raise Fault(f"KiCad finds {len(wrong)} faults in footprints from measurements: " + "; ".join(f"{v['type']}: {v['description']} {[i['description'] for i in v['items']]}" for v in wrong[:8]))
    return f"{count} footprints are as KiCad saves them, and it has nothing to say about {len(names)} from measurements"


# What a part of a board keeps when its library has something else.
OF_DESIGN = ("FP_EXCLUDE_FROM_POS_FILES", "FP_EXCLUDE_FROM_BOM", "FP_BOARD_ONLY", "FP_DNP")


def judge_updates(program, cli, folders, most):
    """Parts that are brought up to date with libraries that were changed. What KiCad finds to be different BoardView has to find too, and
    after that KiCad may find nothing. Parts stay where they are, with what they are connected to and what was changed about them."""
    with tempfile.TemporaryDirectory(prefix="boardview-referee-") as work:
        work = Path(work)
        for who in ("first", "ours", "some"):
            (work / who).mkdir()
        symbols, footprints = libraries(folders)
        return f"{update_footprints(program, cli, footprints, most, work)} and {update_symbols(program, cli, symbols, most, work)} are up to date"


def update_all(program, cli, file, was, libraries, work):
    """Has BoardView do it. Gives what it said about each part before and after."""
    job = {"files": [str(file)], "was": was, "libraries": libraries, "said": str(work / "said.json")}
    (work / "job.json").write_text(json.dumps(job), encoding="utf-8")
    run(program, "--update", work / "job.json")
    said = json.loads((work / "said.json").read_text(encoding="utf-8"))
    for when, what in (("first", "the library that it is from"), ("after", "its library once it is up to date")):
        wrong = [r for r in said[when] if r["changes"] or r["problem"]]
        if wrong:
            raise Fault(f"BoardView finds {len(wrong)} parts that differ from {what}: " + "; ".join(f"{r['name']}: {r['problem'] or ' '.join(r['changes'])}" for r in wrong[:8]))
    return {i: r for r in said["before"] for i in r["ids"]}


def update_footprints(program, cli, all, most, work):
    import pcbnew

    total = sum(len(names) for _, names in all)
    def each(path, names):
        if names:
            some = work / "some" / path.name
            some.mkdir()
            for name in names[:: max(1, min(len(names), total // most))]:
                (some / f"{name}.kicad_mod").symlink_to((path / f"{name}.kicad_mod").resolve())
            run(cli, "fp", "upgrade", "--force", "-o", work / "first" / path.name, some)
            run(program, "--footprints", work / "first" / path.name, work / "ours" / path.name, 1)

    with ThreadPoolExecutor(os.cpu_count()) as pool:
        list(pool.map(lambda a: each(*a), all))
    chosen = [(path.stem, f.stem) for path in sorted((work / "first").glob("*.pretty")) for f in sorted(path.glob("*.kicad_mod"))]
    if not chosen:
        return "no footprints"
    load = lambda who, library, name: pcbnew.FootprintLoad(str(work / who / f"{library}.pretty"), name)
    file, board, across = work / "update.kicad_pcb", pcbnew.BOARD(), int(len(chosen) ** 0.5) + 1
    apart = min(100, 2000 // across)
    (work / "update.kicad_pro").write_text("{}")
    for n, (library, name) in enumerate(chosen):
        footprint = load("first", library, name)
        footprint.SetFPIDAsString(f"{library}:{name}")
        footprint.SetReference(f"X{n}"), footprint.SetValue(f"v {n}")
        place = pcbnew.VECTOR2I_MM(n % across * apart, n // across * apart)
        footprint.SetPosition(place)
        board.Add(footprint)
        if n % 3 == 1:
            footprint.Flip(place, pcbnew.FLIP_DIRECTION_LEFT_RIGHT)
        footprint.SetOrientationDegrees((0, 90, 37, 180, 45, 270, 211.5)[n % 7])
        for number in sorted({p.GetNumber() for p in footprint.Pads() if p.GetNumber() and p.IsOnCopperLayer()}):
            net = pcbnew.NETINFO_ITEM(board, f"{n}/{number}")
            board.Add(net)
            for pad in footprint.Pads():
                if pad.GetNumber() == number:
                    pad.SetNet(net)
    pcbnew.SaveBoard(str(file), board)
    ends = {"was": "first", "is": "ours"}
    about = lambda f: (f.GetReference(), f.GetValue(), tuple(f.GetPosition()), round(f.GetOrientationDegrees(), 4), f.GetLayer())

    def differing(board):
        found = {}
        for footprint in board.GetFootprints():
            own = load("ours", *footprint.GetFPIDAsString().split(":", 1))
            for flag in (getattr(pcbnew, f) for f in OF_DESIGN):
                own.SetAttributes(own.GetAttributes() & ~flag | footprint.GetAttributes() & flag)
            if footprint.FootprintNeedsUpdate(own):
                found[footprint.m_Uuid.AsString()] = footprint.GetFPIDAsString()
        return found

    before = {f.m_Uuid.AsString(): about(f) for f in pcbnew.LoadBoard(str(file)).GetFootprints()}
    wanted = differing(pcbnew.LoadBoard(str(file)))
    said = update_all(program, cli, file, *({library: str(work / who / f"{library}.pretty") for library, _ in chosen} for who in ends.values()), work)
    missed = [name for i, name in wanted.items() if not said[i]["changes"]]
    if missed:
        raise Fault(f"KiCad finds {len(missed)} footprints to be different that BoardView doesn't: " + ", ".join(missed[:8]))
    board, text = pcbnew.LoadBoard(str(file)), read(file)
    left = differing(board)
    if left:
        raise Fault(f"KiCad finds {len(left)} of {len(before)} footprints to be different once they are up to date: " + ", ".join(list(left.values())[:8]))
    for footprint in board.GetFootprints():
        name, n = footprint.GetFPIDAsString(), footprint.GetReference()[1:]
        if before.get(footprint.m_Uuid.AsString()) != about(footprint):
            raise Fault(f"{name} isn't where or what it was: {about(footprint)}, and not {before.get(footprint.m_Uuid.AsString())}")
        had = {p.GetNumber() for p in load("first", *name.split(":", 1)).Pads() if p.GetNumber() and p.IsOnCopperLayer()}
        for pad in footprint.Pads():
            net = f"{n}/{pad.GetNumber()}" if pad.GetNumber() in had and pad.IsOnCopperLayer() else ""
            if pad.GetNetname() != net:
                raise Fault(f"Pad {pad.GetNumber()} of {name} is on the net {pad.GetNetname()!r}, and not on {net!r}")
    edit_in_kicad(file, [])
    for kind, a, b in pairs(tree(text), tree(read(file))):
        if kind == "footprint":
            compare_part(a, b)
    return f"{len(before)} footprints"


def update_symbols(program, cli, all, most, work):
    total = sum(len(names) for _, names in all)

    def each(path, names):
        if names:
            run(program, "--symbols", path, work / "ours" / path.name, max(1, min(len(names), total // most)))

    with ThreadPoolExecutor(os.cpu_count()) as pool:
        list(pool.map(lambda a: each(*a), all))
    chosen = []
    for path, names in all:
        # The ones that the editor changed. Some have another name now.
        left = set(re.findall(r'^\t\(symbol "((?:[^"\\]|\\.)*)"', read(work / "ours" / path.name), re.M)) if names else ()
        chosen += [(path, name) for name in names[:: max(1, min(len(names), total // most))] if name in left]
    if not chosen:
        return "no symbols"
    sheets, across = work / "sheets", int(len(chosen) ** 0.5) + 1
    sheets.mkdir()
    file = sheets / "parts.kicad_sch"
    (sheets / "parts.kicad_pro").write_text("{}")
    file.write_text('(kicad_sch\n\t(version 20260306)\n\t(generator "eeschema")\n\t(uuid "b0a2d71e-0000-4000-9000-000000000001")\n\t(paper "A0")\n\t(lib_symbols)\n)\n')
    save_sheets(cli, sheets)
    place = {"file": file.name, "project": "parts", "place": [(str(path), name, n % across * 127, n // across * 127) for n, (path, name) in enumerate(chosen)]}
    (work / "place.json").write_text(json.dumps([place]), encoding="utf-8")
    run(program, sheets, work / "place.json")
    turned = []
    for n, symbol in enumerate(p for p in lists(tree(read(file))) if p[0] == "symbol"):
        about = next([float(v) for v in l[1:3]] for l in lists(symbol) if l[0] == "at")
        steps = [{"turn": {"about": about, "by": 90 * (n % 4)}}] * (n % 4 > 0) + [{"mirror": {"about": about, "down": False}}] * (n % 3 == 0)
        if steps:
            turned.append({"place": {"ids": [own_id(symbol).strip('"')], "steps": steps}})
    (work / "turn.json").write_text(json.dumps([{"file": file.name, "acts": turned}]), encoding="utf-8")
    run(program, sheets, work / "turn.json")
    save_sheets(cli, sheets)
    rows = "".join(f'\t(lib (name "{p.stem}") (type "KiCad") (uri "{(work / "ours" / p.name).as_posix()}") (options "") (descr ""))\n' for p in dict.fromkeys(p for p, _ in chosen))
    (sheets / "sym-lib-table").write_text(f"(sym_lib_table\n\t(version 7)\n{rows})\n", encoding="utf-8")

    def differing():
        run(cli, "sch", "erc", "--severity-all", "--format", "json", "-o", work / "erc.json", file)
        found = [v for s in json.loads(read(work / "erc.json"))["sheets"] for v in s["violations"] if v["type"].startswith("lib_symbol")]
        return {v["items"][0]["uuid"]: v["description"] for v in found}

    wanted, before = differing(), netlist(cli, file, work / "before.xml")[0]
    said = update_all(program, cli, file, *({p.stem: str(folder(p)) for p, _ in chosen} for folder in (lambda p: p, lambda p: work / "ours" / p.name)), work)
    missed = [what for i, what in wanted.items() if not said[i]["changes"]]
    if missed:
        raise Fault(f"KiCad finds {len(missed)} symbols to be different that BoardView doesn't: " + "; ".join(missed[:8]))
    left = differing()
    if left:
        raise Fault(f"KiCad finds {len(left)} of {len(said)} symbols to be different once they are up to date: " + "; ".join(list(left.values())[:8]))
    if netlist(cli, file, work / "after.xml")[0].keys() != before.keys():
        raise Fault("KiCad's netlist has other parts once they are up to date")
    text = read(file)
    save_sheets(cli, sheets)
    compare("parts.kicad_sch up to date", text, read(file))
    return f"{len(said)} symbols"


def main(program, cli, *folders):
    if folders[0] in ("--one", "--mistake"):
        try:
            print(judge(program, cli, Path(folders[1]), folders[0] == "--mistake"))
        except Fault as fault:
            print(fault)
            sys.exit(1)
        return
    if folders[0] == "--parts":
        try:
            print(judge_parts(program, cli, folders[2:], int(folders[1])))
        except Fault as fault:
            print(fault)
            sys.exit(1)
        return
    if folders[0] == "--project":
        try:
            print(judge_project(program, cli, *map(Path, folders[1:])))
        except Fault as fault:
            print(fault)
            sys.exit(1)
        return
    if folders[0] == "--anew":
        try:
            print(judge_anew(program, cli, Path(folders[1])))
        except Fault as fault:
            print(fault)
            sys.exit(1)
        return
    if folders[0] == "--nets":
        try:
            print(judge_nets(program, cli, Path(folders[1])))
        except Fault as fault:
            print(fault)
            sys.exit(1)
        return
    if folders[0] == "--wires":
        try:
            print("ok   ", judge_wires(program, cli, folders[1]))
        except Fault as fault:
            print("WRONG", fault)
            sys.exit(1)
        return
    if folders[0] == "--turned":
        try:
            with tempfile.TemporaryDirectory() as work:
                judge_turned(program, Path(folders[1]), Path(work))
            print("a board with pads that are others on each layer, pictures, tables, barcodes and a tuned track is the same, turned and flipped")
        except Fault as fault:
            print(fault)
            sys.exit(1)
        return
    if folders[0] in ("--symbols", "--footprints", "--updates"):
        try:
            print({"--symbols": judge_symbols, "--footprints": judge_footprints, "--updates": judge_updates}[folders[0]](program, cli, folders[2:], int(folders[1])))
        except Fault as fault:
            print(fault)
            sys.exit(1)
        return
    # Some of KiCad's own parts too, if they are there.
    installed = [f"{place}/{what}" for place in INSTALLED for what in ("symbols", "footprints") if Path(place, what).is_dir()]
    projects = [p for folder in folders for p in kinds(Path(folder), ".kicad_pro") if any(p.with_suffix(e).exists() for e in (".kicad_pcb", ".kicad_sch"))]
    if not projects:
        sys.exit("There are no projects in " + " and ".join(folders))

    # Each in a process of its own: KiCad's module can end the whole one.
    def start(*what):
        done = subprocess.run([sys.executable, "-I", __file__, program, cli, *map(str, what)], capture_output=True, text=True)
        # KiCad complains about fonts and about having no window. That matters only if nothing else was said.
        return done.returncode, (done.stdout or done.stderr).strip()[-1500:]

    wrong = 0
    with ThreadPoolExecutor(os.cpu_count()) as pool:
        others = {"a new project": pool.submit(start, "--project")} | {f"{p.stem} with other sheets": pool.submit(start, "--project", p) for p in projects if p.with_suffix(".kicad_sch").exists()}
        others |= {f"nets of {p.stem}": pool.submit(start, "--nets", p) for p in projects if p.with_suffix(".kicad_sch").exists()}
        others |= {f"{p.stem} from nothing": pool.submit(start, "--anew", p) for p in projects if p.with_suffix(".kicad_sch").exists() and is_small(p)}
        others |= {"turned.kicad_pcb": pool.submit(start, "--turned", Path(__file__).parents[1] / "src-tauri/kicad/tests/turned.kicad_pcb"), "placed from libraries": pool.submit(start, "--parts", 400, *folders, *installed), "symbols that were changed": pool.submit(start, "--symbols", 2000, *folders, *installed), "footprints that were changed": pool.submit(start, "--footprints", 1000, *folders, *installed), "brought up to date": pool.submit(start, "--updates", 200, *folders, *installed)}
        for project, (fault, said) in zip(projects, pool.map(lambda p: start("--one", p), projects)):
            wrong += fault != 0
            print(f"{'WRONG' if fault else 'ok   '} {project.stem}: {said}", flush=True)
        for what, done in others.items():
            fault, said = done.result()
            wrong += fault != 0
            print(f"{'WRONG' if fault else 'ok   '} {what}: {said}", flush=True)
    # A referee that sees nothing is no use.
    if any(p.with_suffix(".kicad_pcb").exists() for p in projects):
        fault, said = start("--mistake", next(p for p in projects if p.with_suffix(".kicad_pcb").exists()))
        if not fault or "BoardView wrote  '(at" not in said:
            sys.exit(f"A number with a decimal too few wasn't noticed: {said}")
        print(f"A number with a decimal too few, made on purpose, was noticed: {said}")
    sys.exit(f"KiCad disagrees about {wrong} of {len(projects)} projects and the parts of libraries." if wrong else 0)


main(*sys.argv[1:])
