# BoardView

Shows KiCad boards and schematics, side by side. Click a part in one and it is found in the other.
It is the third of a set: [StepView](https://github.com/danielfoord/stepview) shows 3D parts and
[JobView](https://github.com/danielfoord/jobview) keeps works orders.

![A board and its schematic, with one part selected](docs/dark.png)

It only reads. Your KiCad files are never changed, nothing leaves the computer, and KiCad doesn't have to be installed.

## Use

**Open Folder…** finds every KiCad project in a folder and lists them. The last one opens again next time.

- Drag or use two fingers to move. Pinch, turn the mouse wheel or use ⌘+ and ⌘− to zoom. ⌘0 shows everything.
- Click a part or a track. Click again for what is under it.
- Double-click a sheet to open it.
- ⌘F finds parts by reference, value or any field, and nets.
- Layers are on the left. **Back** shows the board from behind.
- When KiCad saves a file, the drawing follows and stays where it was.

From the terminal:

```sh
devbox run dev                      # the last folder
devbox run dev /path/to/a/folder    # a folder
```

### Links from other apps

`boardview://open?file=/full/path/main.kicad_pcb&part=U3&net=GND` opens the board, selects the part and the net, and
moves to the part. `file` is a board, a sheet or a project of KiCad (`.kicad_pcb`, `.kicad_sch` or `.kicad_pro`).
`part` is a reference and can be repeated; it and `net` can be left out. As in any link, spaces and signs such as `/`,
`+` and `&` in names are written as `%20`, `%2F`, `%2B` and `%26`.

A link only opens. It is refused if it isn't the full path of such a file, and what it names but isn't there is said.
macOS only, and only once the app has been built and opened.

## What isn't there

- Rule checks, 3D and measuring. KiCad does those.
- Links to and from StepView and JobView, and MCP.
- Installers and updates. So far it is started from its source.
- Pads and vias with another shape on each layer: the front's shape is drawn on all of them.
- Pictures in schematics or on boards, tables and dimensions.
- Text in a font of the system can look a little different from KiCad's.
- Sheets that are used more than once need files of KiCad 7 or later. Older files show, with one sheet's references on all of them.
- Without a board, a net has the name of its label on each sheet.

## Work on it

[Devbox](https://www.jetify.com/devbox) brings the tools.

```sh
devbox run test     # what CI runs, and the linter
devbox run dev      # the app, following changes to the source
devbox run build    # an app to install
npm run smoke       # starts the real app with the example
```

- `src-tauri/` finds the projects, reads files and looks for changes. It refuses anything that is not a KiCad file.
- `src/project.ts` puts a project together, `src/scene.ts` draws it, `src/pick.ts` knows what was clicked.
- `src/kiviewer/` reads KiCad's files. It comes from KiViewer: see its [README](src/kiviewer/README.md).
- `examples/night-light` is a made-up board that the tests use. It has a sheet that is used twice, a part in three units, and pads that are custom, cut, slanted or beside their hole.

## Licence

MIT: [LICENSE](LICENSE). The code in `src/kiviewer` is © 2026 Sainsbury Wellcome Centre, under
[BSD-3-Clause](src/kiviewer/LICENSE). The letters in it are KiCad's stroke font, in the public domain (CC0).
