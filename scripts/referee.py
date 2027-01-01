"""KiCad judges what BoardView writes. Run it with `npm run referee`.

For each project, KiCad saves its files. Then BoardView's library and KiCad each make the same edits to a copy:

- The boards have to be the same, letter for letter. KiCad's is edited with its own Python module. Two
  things don't count, as KiCad changes them each time it saves, also without any edit: the order of what is on the board,
  and a few numbers, such as 130.2 and 130.199999 by turns.
- KiCad has no such module for schematics. It opens BoardView's sheets and saves them again, and nothing may change by
  that. Its netlist has to have the new values, and nothing else new.

It needs KiCad's own Python: referee.py <program> <kicad-cli> <folder with projects>...
<program> is the example `referee` of src-tauri/kicad.
"""

import json
import os
import shutil
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as xml
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

FILES = (".kicad_pro", ".kicad_pcb", ".kicad_sch", ".kicad_sym", ".kicad_wks", ".kicad_dru")
# What has to be written in a special way.
VALUES = ['4k7 "x"', "10 µF \\ 5 %", "a (b) c", "two\nlines", "x" * 120]
# In nanometres. Less than a track is wide: KiCad gives a track the net of a pad that comes to lie on it.
MOVES = [(12347, -33331), (10000, 20000), (-15000, 100), (0, 10)]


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


def edit_in_kicad(path, edits):
    import pcbnew

    board = pcbnew.LoadBoard(str(path))
    footprints = {f.m_Uuid.AsString(): f for f in board.GetFootprints()}
    for edit in edits:
        if "ids" in edit:
            for footprint in (footprints[i] for i in edit["ids"] if i in footprints):
                footprint.SetValue(edit["value"])
        else:
            footprints[edit["id"]].SetPosition(pcbnew.VECTOR2I(edit["x"], edit["y"]))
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
    # A zone or a dimension in a footprint is written with its place on the board, not in the footprint, so more has to change.
    footprints = [f for f in footprints if not list(f.Zones()) and not any("DIM" in type(g).__name__ for g in f.GraphicalItems())]
    for footprint, (x, y) in zip(footprints[:: max(1, len(footprints) // len(MOVES))], MOVES):
        at = footprint.GetPosition()
        edits.append({"id": footprint.m_Uuid.AsString(), "x": at.x + x, "y": at.y + y})
    return edits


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
        said = f"{len(edits)} edits"
        if board.exists():
            edit_in_kicad(kicads / board.name, edits)
            texts = read(ours / board.name), read(kicads / board.name)
            try:
                compare(board.name, *texts)
            except Fault:
                before = read(board)
                edit_in_kicad(board, [])
                compare(board.name, *texts, before, read(board))
            said += ", the board is the same"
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
            said += f", {len(before)} sheet{'s' * (len(before) != 1)} and {len(parts)} parts in the netlist too"
        return said


def main(program, cli, *folders):
    if folders[0] in ("--one", "--mistake"):
        try:
            print(judge(program, cli, Path(folders[1]), folders[0] == "--mistake"))
        except Fault as fault:
            print(fault)
            sys.exit(1)
        return
    projects = [p for folder in folders for p in kinds(Path(folder), ".kicad_pro") if any(p.with_suffix(e).exists() for e in (".kicad_pcb", ".kicad_sch"))]
    if not projects:
        sys.exit("There are no projects in " + " and ".join(folders))

    # Each in a process of its own: KiCad's module can end the whole one.
    def start(project, how="--one"):
        done = subprocess.run([sys.executable, "-I", __file__, program, cli, how, str(project)], capture_output=True, text=True)
        # KiCad complains about fonts and about having no window. That matters only if nothing else was said.
        return done.returncode, (done.stdout or done.stderr).strip()[-1500:]

    wrong = 0
    with ThreadPoolExecutor(os.cpu_count()) as pool:
        for project, (fault, said) in zip(projects, pool.map(start, projects)):
            wrong += fault != 0
            print(f"{'WRONG' if fault else 'ok   '} {project.stem}: {said}", flush=True)
    # A referee that sees nothing is no use.
    if any(p.with_suffix(".kicad_pcb").exists() for p in projects):
        fault, said = start(next(p for p in projects if p.with_suffix(".kicad_pcb").exists()), "--mistake")
        if not fault or "BoardView wrote  '(at" not in said:
            sys.exit(f"A number with a decimal too few wasn't noticed: {said}")
        print(f"A number with a decimal too few, made on purpose, was noticed: {said}")
    sys.exit(f"KiCad disagrees about {wrong} of {len(projects)} projects." if wrong else 0)


main(*sys.argv[1:])
