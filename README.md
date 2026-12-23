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

## What isn't there

- Rule checks, 3D and measuring. KiCad does those.
- MCP, and links to other apps.
- Pictures other than PNG and JPEG, and very large ones. It says so where there is one.
- Sums in cells of tables (`@{…}`), and tables and boxes with text inside a symbol.
- Dimensions from KiCad 5 say what the file says. KiCad now writes them in inches.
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
- `examples/test-card` is another, with every kind of dimension, tables, boxes with text, pictures, and pads and vias with their own copper on each layer.

## Licence

MIT: [LICENSE](LICENSE). The code in `src/kiviewer` is © 2026 Sainsbury Wellcome Centre, under
[BSD-3-Clause](src/kiviewer/LICENSE). The letters in it are KiCad's stroke font, in the public domain (CC0).
