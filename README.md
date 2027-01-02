![BoardView: Find it on the board.](docs/banner.png)

# BoardView

Shows KiCad boards and schematics, side by side. Click a part in one and it is found in the other. Change its value,
and it changes in both.
It is the third of a set: [StepView](https://github.com/danielfoord/stepview) shows 3D parts and
[JobView](https://github.com/danielfoord/jobview) keeps works orders.

![A board and its schematic, with one part selected](docs/dark.png)

Your KiCad files stay as they are until you save. Then only what you edited is different in them, and a copy of the
version before is kept. Nothing of them leaves the computer, and KiCad doesn't have to be installed. The pencil in the
toolbar turns editing off, for those who only want to look.

## Install

Download BoardView from [Releases](https://github.com/danielfoord/boardview/releases):

| System | File |
| --- | --- |
| macOS 14.5 or later, Apple silicon and Intel | `.dmg` |
| Windows 10 or later, 64-bit | `-setup.exe` |
| Linux, 64-bit | `.AppImage` (make it executable, then run it), `.deb` or `.rpm` |

The files are not signed by a registered developer, so the first start needs your permission:

- **macOS**: open BoardView once, then choose Open Anyway under System Settings ▸ Privacy & Security.
- **Windows**: in the SmartScreen window, choose More info, then Run anyway.

`SHA256SUMS` in each release has the checksums. `LICENSES.txt`, installed with the app, has the licences of
everything in it.

It is made and used on macOS. On Windows and Linux it is only tested automatically: the tests run, and the app
starts and shows a board.

BoardView looks for a new version on GitHub when it starts and then once a day, and shows a button when there is one.
It installs nothing until you say so, and only what is signed with its own key. That look asks GitHub for one public
file. To turn it off, choose BoardView ▸ Check for Updates… (in the status bar on Windows and Linux) and untick it.

The only other thing that goes over the network is getting [KiCad's libraries](#libraries), if you ask for them. Nothing of your
designs is ever sent.

## Use

**New Project…** (`⌘N`) [makes one](#new-projects-and-sheets). **Open Folder…** finds every KiCad project in a folder and lists them. Each project that you open gets a tab. The one
in front opens again next time.

- Use two fingers, the right or middle button of the mouse, or Space and a drag to move. Pinch, turn the mouse wheel or
  use `⌘+` and `⌘−` to zoom. `⌘0` shows everything.
- Click a part, a track or anything else. Click again for the track's net, and for what is under it.
- Double-click a sheet to open it.
- `⌘F` finds parts by reference, value or any field, and nets.
- Layers are on the left. **Back** shows the board from behind.
- When KiCad saves a file, the drawing follows and stays where it was.

Each tab keeps its own place on the board and on every sheet, its selection, layers, side of the board and which
drawings show. A new tab starts with the settings in use. Projects behind other tabs follow KiCad too. What is open
already isn't opened twice: you get its tab. Tabs can be of different folders, and the list on the left is of the folder
of the tab in front.

`⌘W` closes a tab, and so does the middle button of the mouse. `⌃Tab` and `⌃⇧Tab`, or `⌘⇧]` and `⌘⇧[`, go to the next
and the previous one. On Windows and Linux it is `Ctrl` instead of `⌘`. On macOS `⇧⌘W` closes the window.

From the terminal:

```sh
devbox run dev                      # the last folder
devbox run dev /path/to/a/folder    # a folder
```

### Shortcuts

The first time, BoardView asks whether you want its own shortcuts or KiCad's. This page names its own. Both have `M` to move, `R` to
turn, `F` to flip, `X` and `Y` to mirror on a sheet, `G` to move with the wires and `Delete`. These are others with KiCad's:

| | BoardView | KiCad |
| --- | --- | --- |
| Zoom in, zoom out, show everything | `⌘+` `⌘−` `⌘0` | also `F1` `F2` `Home` |
| Reload | `⌘R` | also `F5` |
| Move with wires | `G` | also `D` on a board |
| Select what is connected | `⇧⌘A` | `U` on a board |
| Select nothing | | `⇧⌘A` |
| Select in a box without a mouse | `B` | |
| Change the value | `V` | `V` on a sheet |
| Change the reference, the footprint | | `U`, `F` on a sheet |
| Label for the whole project | `⇧L` | `⌘L` |
| Draw buses | `⇧W` | `B` on a sheet |
| Duplicate as an array | | `⌘T` |

**Commands and Shortcuts** (`⇧⌘P`, or the keyboard in the toolbar) lists everything that BoardView can do. Type to find something,
by KiCad's name for it too, and click it to do it. Click a shortcut there to change it, **+** to add one and **×** to take it away. If
another command has it already, BoardView says which, and you choose. Cut, copy, paste, `Esc`, `Enter`, `Space` and the arrow keys
always do the same.

The status bar says what the pointer does now: select, measure, draw wires, or what is being moved or pasted.

### Select

- Drag a box from left to right to take what is completely inside, or from right to left to take also what it touches.
- `⇧` and a click or a box add to what is selected. A click with `⇧` on what is selected takes it away.
- `⌘A` selects everything in the drawing, and `⇧⌘A` what is connected to the selected tracks or wires, up to the next pads.
- **Can be selected**, under the layers, says what clicks and boxes find, such as only tracks.
- A click on a member of a group selects the group, and another one the member.
- Without a mouse: with nothing selected, the arrow keys move a crosshair, with `⇧` ten steps at once. `Enter` clicks there,
  `⇧Enter` adds, and `B` begins a box that `Enter` ends.
- `Esc` goes back one step: out of what you began, then to nothing selected. What the arrow keys have moved stays.

With editing turned off, a drag moves the drawing, and a click on a track selects its whole net.

### Grid, units and measuring

- The grid's size is in the status bar, and each drawing has its own: a schematic starts with 50 mil (1.27 mm), where the
  pins of KiCad's symbols are. `N` takes the next finer one and `⇧N` the next coarser. When zoomed out, only every second,
  fifth or tenth dot shows, and so on.
- What is placed or measured goes to the nearest pad, pin, end, middle or centre, and else to the grid. Hold `⌘` (`Ctrl`) to
  put it anywhere.
- `⌘U` or a click on the unit in the status bar goes from millimetres to mils and inches.
- `⇧⌘M` measures: click two points, or drag from one to the other. `Esc` ends it.

### Move, turn and delete

- Drag a part, or anything that is selected, to move it. A drag from anywhere else draws a box, also over a zone or a track of
  a board: click those first.
- `M` picks up what is selected, and a click or `Enter` puts it down. `Esc` leaves it where it was.
- On a sheet, wires follow a drag and stay connected. They go around what they have no business with, and leave a pin the way it
  points. `G` picks something up with its wires, and with `M` they stay behind.
- The arrow keys move what is selected along the grid, with `⇧` ten steps at once. What you do with them in one go is undone
  in one go.
- `R` turns to the left and `⇧R` to the right. `F` has a part go to the other side of the board. `X` and `Y` mirror on a sheet.
  All of them also work while you hold something.
- Click **X**, **Y** or **Angle** in the details to type a place: `12.7`, `500 mil`, `0.5 in`. On a board any angle will do, and on
  a sheet 0, 90, 180 and 270. A picture stays upright at any angle in between, as in KiCad.
- A track with a tuned length is selected and moved whole. A table that is mirrored on a sheet can still be read.
- `⌫` deletes.
- What is locked stays where it is, and BoardView says so.

What you pick up by a pin, a pad or an end goes onto other pins, pads and ends exactly, at any zoom. Picked up elsewhere, it is its
own place in the file that goes to the grid.

Once something of copper has moved, the zones no longer fit what is around them. The status bar says so until they are filled
again, for now in KiCad. Tracks don't follow a part yet.

### Draw wires

`W`, or the wire in the toolbar, draws wires on a sheet until you press `Esc`:

- Click where a wire begins and where it turns. It ends with one click on a pin, a label or another wire. Anywhere else, click twice
  or press `Enter`. You can also drag from one place to the other.
- It leaves a pin the way the pin points. `/` puts the corner on the other side, and `⇧Space` goes from right angles to slanted
  wires and to any angle.
- `⌫` or `⌘Z` takes back the last corner, and `Esc` the whole wire.
- A dot appears where three ends meet, or where a wire goes over a pin or the end of another one, and goes once it isn't needed. Two
  wires that only cross have no dot, and aren't connected.
- Drag a wire, its corner or its loose end to move it. What it is connected to stays connected.
- If two nets with names of their own would become one, it turns red and says which, before you click or let go.

`Q` marks pins that stay open. Click a pin, or a mark to take it away. **Place ▸ No-Connect Marks on All Unused Pins** marks those of
the selected parts at once. A pin that gets a wire loses its mark.

### Name nets

`L`, or the label in the toolbar, asks for a name and has a label hang on the pointer. Click where it goes. Choose where its name counts:

| | |
| --- | --- |
| This sheet (`L`) | Joins what has this name on the same sheet. |
| Whole project (`⇧L`, with KiCad's shortcuts `⌘L`) | Joins what has this name on every sheet. |
| Sheet above (`H`) | Goes with the pin of this name on the sheet above. |
| Net class | Puts the net into a net class. It gives it no name. |

- While you type, the names that there are show below, those that fit best first. Take one with `↓` or a click. If a name joins less
  than you may think, it says so.
- After one is placed the next one hangs on the pointer, until you press `Esc`. With **The next one is D1** the number in the name
  goes up each time.
- A label turns away from the wire that you hold it on. `R` turns it another way.
- Click a label to change its name, where that counts and its shape in the details. That changes this label only.

**Edit ▸ Rename the Net…**, also in the details of a wire, a label or a net, gives a net another name everywhere: its labels, supplies
and pins of sheets, on the board and in the net classes. It lists what changes before you do it. No pin gets on another net: if one
would, such as with a name that is taken, it says so and changes nothing. A net that is in a bus gets the name there too, and a bus
with all of its nets. Where the name of the bus leaves no room for that, as `D[0..7]` does for one net of eight, it says which to change.

### Draw buses

`⇧W`, or the bus in the toolbar, draws buses the way wires are drawn. A bus has the nets in it that its name says. Put a label on it,
on both sheets with **Sheet above** if it goes to another one:

| | |
| --- | --- |
| `D[0..7]` | Eight nets, `D0` to `D7`. |
| `USB{DP DM}` | `USB.DP` and `USB.DM`. Without `USB` they are `DP` and `DM`. |
| `SENSOR{I2C}` | The nets of the group `I2C`. |

- Click a bus to see its nets in the details, each with the pins that it goes to.
- `C`, or **Take Nets out…** in the details, takes nets out of the selected bus: those that you tick hang on the pointer, each with an
  entry, a wire and a label. Hold them on the bus and click. `X` has them on its other side.
- `Z` places entries by themselves.
- A wire that only ends on a bus isn't connected to it. It takes an entry, and a label with the name of a net in the bus.
- **Edit ▸ Names for Groups of Nets…** has the groups of the project.

### Copy and paste

- `⌘C`, `⌘X` and `⌘V` work on a drawing and between projects in different tabs. What is on the clipboard is KiCad's own text,
  so it also goes to KiCad and comes from there. A part that is copied takes its symbol along.
- What you paste hangs on the pointer until you click. Turn, flip or mirror it on the way, or let go of it with `Esc`.
- A reference that is taken gets the next free number, also where else the sheet is used. Tick **Keep the references** to have
  them stay as they are.
- `⌘D` duplicates what is selected, and leaves the clipboard alone.
- **As an Array…** makes several at once, in rows and columns or around a circle. **Edit ▸ Duplicate as Array…** does the same
  with what is selected as the first one.
- Wires get a dot where they end on another wire.
- A sheet can be pasted within its project. Everything on it gets new references. Into another project it can't be taken yet: that
  doesn't have its file.

A footprint that gets another reference is no longer tied to a symbol in the schematic.

### New projects and sheets

**File ▸ New Project…**, also on the page that greets you, makes a project in a folder of its own: a board and a sheet, both empty, with
KiCad's settings. It can also start as a copy of another one of yours. The copy gets the new name everywhere, and says beforehand how many
files it takes. Nothing that is there is ever written over.

- **Sheets**, at the left, lists them in the order of their pages. **+** adds one, new or from a file. Drag a sheet to another place, double-click
  it for another name, and remove it with **⋯**. The pages are numbered again, and everything that is on a sheet stays connected.
- A sheet that you remove leaves its file where it is. Only if you choose so it goes too, once you save, and a copy is kept.
- **File ▸ Page and Title…** has the paper, the title, the date, the revision, the company and the comments of the sheet or the board in
  front. Tick what is to be the same on all sheets.
- The border and the title block can be drawn by a drawing sheet of your own (`.kicad_wks`). One from elsewhere is copied into the project.
- Around a board they are the layer **Drawing sheet**, which is off as soon as there is something on the board.

### Place parts

`A` (or the chip with a plus in the toolbar) finds a symbol in all libraries, or a footprint if the board is in front. Type a few
letters, go through what is found with `↓` and `↑`, and press `Enter`: it hangs on the pointer. A click places it, and the next click
another one, until `Escape`. For three resistors that is `A`, `r`, `Enter` and three clicks. With nothing typed, the ones that you
placed last come first.

- It looks in the name, the description, the keywords and the fields, and the best match comes first. `8 pins`, or `8 pads`, leaves
  those with as many.
- The symbol and its footprint are shown beside the list, with the datasheet's link.
- `⌘Enter`, or a click on the footprint, chooses another one. Only those that fit are listed: as the symbol asks for, and with as
  many pads as it has pins. Untick **Only those that fit** to see all. BoardView remembers it for the next time.
- A symbol gets the next free reference.
- Turn and mirror it while it hangs on the pointer. The next one is turned the same way.
- Where a pin touches another pin, a wire or a label, a ring shows before you click that they will be connected.
- **Parts with several units**: the next unit that is free is offered, and the list in the bar below has the others and a new part.
  What isn't placed yet comes first in the dialog, and the details of the part have it under **Not placed**. Click it to place it.
- **Power symbols** (`P`): only the symbols for a net, such as GND. Type another name under **Net** if there is none for yours. They
  join everything with that net on every sheet. **Make One for a Single Sheet…** makes one that only joins its own sheet.

### Make and change symbols

**New Symbol…** and **Edit…**, where you place parts, open the editor. For a symbol on a sheet it is `⌘E`.

- **From a table**: copy the table of the pins from a datasheet, a spreadsheet or a CSV file, and choose **Pins from a Table…**.
  BoardView finds the numbers, the names and the types, and shows what it understood. Then it draws a box with supplies at the top,
  grounds at the bottom, inputs at the left and outputs at the right. Columns named **Side** and **Unit** count too.
- **Pins** has them all in a table, to go through or to paste several cells into. **Arrange around a Box** sorts them onto the sides
  that they have there.
- **Drawing** has tools for pins, rectangles, lines, circles, arcs and texts, under the keys `1` to `7`. What is selected is moved,
  turned, mirrored and duplicated as on a sheet, and has its properties at the right. Pull at a handle to change a shape. Hold `⌘` to
  leave the grid.
- A symbol can have several units, a second drawing for De Morgan, and fields of its own. One that is drawn as another, as many of
  KiCad's are, has only fields, until you give it a drawing of its own.
- **To check** says what is probably wrong: two pins with the same number, a pin off the grid of 1.27 mm, a type that is missing.
  Click it to see which.
- **Save in** says where it goes: to one of your libraries, or only to this schematic. KiCad's own libraries stay as they are, since
  KiCad replaces them when it is updated. Saved only to the schematic, all of its symbols that looked the same change with it.

### Make and change footprints

**New Footprint…** and **Edit…** are where you place parts while the board is in front. For a part on the board `⌘E` opens its footprint
in its library.

- **From Measurements…** makes a footprint from the numbers in a datasheet: with two ends, with leads at two or four sides, with pins
  through the board, or with a grid of balls. Write `2.9 – 3.1` or `3.0 ±0.1`, and the pads get the room for solder that IPC-7351 asks
  for. Or write how large the datasheet wants them. The pad in the middle of a chip gets its openings for paste and its holes.
  The body, the mark at pin 1, the courtyard and a name like those of KiCad's own come with it.
- **Repeat It…** makes a row, a grid or a circle of a pad, and numbers them.
- Pads have every shape that KiCad has, with holes and slots, cut corners, and margins for mask and paste of their own. Draw shapes,
  select them, and **Make a Pad of Them**. **Take It Apart** gives the shapes back.
- Lines and texts go on the layer that **Draw on** names. **Draw the Courtyard** puts one around all of it.
- **3D Models** have their file, and how they are moved, turned and scaled. BoardView doesn't show them yet.
- **To check** says what is probably wrong: no courtyard or an open one, pads that touch or are less than 0.1 mm apart, a pad without
  a number, a hole as large as its pad.

What is on a board already stays as it is when its library changes. If you opened the footprint of a part on the board, tick **Change R1
and R2 on the board too** to have both in one step.

### Update parts and swap them

A schematic has its own copy of each symbol, and a board of each footprint. If the library has another one by now, the details of the
part say so. **Edit ▸ Update from Libraries…** lists all that differ, and what the difference is. It shows the part over the one in
the library: grey is in both, red only here, and blue only in the library.

- Tick one part, all of the same, or all of them, and choose **Update**. Nothing moves, and nets, references and fields stay.
- What was changed in the design stays too, such as a field or where a text is. Tick it below the list to have it as in the library.
- **Edit ▸ Swap for Another…** puts another symbol or footprint in the place of the selected ones. Pins and pads with the same numbers
  keep their nets, and before you swap it says what would lose one. Tracks don't follow the pads yet.
- A footprint that is swapped on the board changes in the schematic too. A symbol without a footprint leaves the one that the part has.

### Edit

Click a value in the details to change it: the reference, the value, the footprint or any other field of a part, its side of the
board, where things are and how far they are turned, and the width of tracks and lines. It changes in the schematic and on the
board at once. **Add a Field…** gives a part a new one.

- With several things selected, what you type is for all of them. **Different** says that they don't have the same now.
- A reference that is taken, or can't be one, is said beside the field. Nets that KiCad named after a pin, such as `Net-(R1-Pad1)`,
  get their new name on the board when you update it from the schematic in KiCad.
- `⌘E` changes [what its symbol looks like](#make-and-change-symbols), or on the board [its footprint](#make-and-change-footprints).
- Another footprint that you type is only set in the schematic. [Swap it](#update-parts-and-swap-them) on the board to change both.
- No tracks or shapes can be drawn yet, and no sheet on another one: [the plan](https://github.com/danielfoord/boardview/issues/23) has what comes next.

**Parts** (`⌘4`) has all parts in a table, with a column for each field. To fill in many at once, select cells with a drag or with
`⇧`, type, and press `Enter`. `⌘` adds one or takes it out. Click a name of a column to sort by it, and type into **Filter** to only
see the parts with those words. The rows stay where they are while you fill them in.

- `⌘Z` undoes, `⇧⌘Z` does it again, also after saving. `⌘S` saves. A dot on the tab says that something isn't saved.
- Only files that KiCad 10 has saved can be edited. Older ones show, and the details say why they can't be edited.
- If KiCad has the file open, BoardView asks before the first change. As long as you have changes that aren't saved,
  KiCad warns too when it opens them, because BoardView puts the same kind of lock file beside the board or the first sheet.
- If another program has changed a file that you have changed too, nothing is written over. You look at both versions and
  choose.
- If BoardView ends before you could save, it offers the changes the next time, all but the last few seconds.

The versions before each save are in the folder `backups`, by project and time (in UTC). They stay for 30 days, at most 50 of each
project, and the last five for longer. If you choose the other version, or save without restoring what was offered, yours goes there too:

| System | Folder |
| --- | --- |
| macOS | `~/Library/Application Support/io.github.danielfoord.boardview/backups` |
| Windows | `%LOCALAPPDATA%\io.github.danielfoord.boardview\backups` |
| Linux | `~/.local/share/io.github.danielfoord.boardview/backups` |

### Libraries

**File ▸ Libraries…** (also in Commands and Shortcuts) lists the libraries of symbols and footprints that a project can use, and how
much is in each. They are found as KiCad finds them: in the project's own tables, `sym-lib-table` and `fp-lib-table`, and in those for
all projects, also if they name others with variables such as `${KIPRJMOD}`. One that can't be read says why, and the rest still work.

- **New Library…** makes one in the project's folder, and **Add…** takes one that is there already, for this project or for all.
  **Remove** only takes it out of the list. Its files stay.
- All of this can be undone, and is written when you save. A library for all projects goes into KiCad's own table, which KiCad reads
  when it starts.
- BoardView doesn't come with KiCad's libraries. It uses those of an installed KiCad 10. Without one it offers to get them, there
  and where you place parts, and does nothing until you say so. They come from KiCad's librarians at
  [gitlab.com/kicad/libraries](https://gitlab.com/kicad/libraries), 24 MB for 474 MB on the disk, and BoardView checks that they are
  what they should be. They are in its own folder, which it names, with their licence. To be rid of them, delete that folder.
  3D models don't come with them.
- KiCad's have more than 38,000 parts. They are read once, which takes a few seconds, and after that only what has changed.

### Parts and works orders

If the board belongs to a [JobView](https://github.com/danielfoord/jobview) project, the details of a component say which part
it is there, what it costs, whether it is here, and which works order solders the board. One that isn't on the parts list says
so. On macOS, **Open in JobView** shows the part there (JobView 0.7 or later). BoardView only reads the project, and follows it
when it changes.

### Links from other apps

`boardview://open?file=/full/path/main.kicad_pcb&part=U3&net=GND` opens the board, selects the part and the net, and
moves to the part. `file` is a board, a sheet or a project of KiCad (`.kicad_pcb`, `.kicad_sch` or `.kicad_pro`).
`part` is a reference and can be repeated; it and `net` can be left out. As in any link, spaces and signs such as `/`,
`+` and `&` in names are written as `%20`, `%2F`, `%2B` and `%26`.

A project that is open already comes to the front. A link only opens. It is refused if it isn't the full path of such a
file, and what it names but isn't there is said. macOS only, and only once the app has been built and opened.

## What isn't there

- Routing, rule checks and 3D. KiCad does those.
- MCP.
- Pictures other than PNG, JPEG and GIF, and very large ones. It says so where there is one.
- Barcodes on a board. They stay in the file, and move with the part that they are in.
- Sums in cells of tables (`@{…}`), and tables and boxes with text inside a symbol.
- Dimensions from KiCad 5 say what the file says. KiCad now writes them in inches.
- Text in a font of the system can look a little different from KiCad's.
- Sheets that are used more than once need files of KiCad 7 or later. Older files show, with one sheet's references on all of them.
- Without a board, a net has the name of its label on each sheet.

## Work on it

[Devbox](https://www.jetify.com/devbox) brings the tools.

```sh
devbox run test         # what CI runs, and the linter
devbox run dev          # the app, following changes to the source
devbox run build        # an app to install
npm run smoke           # starts the real app with the example
npm run referee         # has KiCad judge what BoardView writes, if it is installed
devbox run changelog    # what the next release will say
```

- `src-tauri/` finds the projects, reads files and looks for changes. It refuses anything that is not a KiCad file.
- `src-tauri/kicad/` is the library that edits KiCad's files, with undo, keeping every byte that wasn't edited. It knows no disk and no window.
- `src-tauri/src/edit.rs` has the open projects with their changes, and `save.rs` is the only place that writes over them.
  `lock.rs` has KiCad's lock files, and `unsaved.rs` what is kept in case of a crash.
- `src-tauri/src/create.rs` makes new projects, and `sheets.rs` changes their sheets and pages. In `src-tauri/kicad/src`, `new.rs` has what
  is in a new project, `tree.rs` its sheets, `page.rs` the paper and the title block, and `json.rs` changes one value in the settings.
  `src/ui/new-project.ts`, `sheet-list.ts` and `page-settings.ts` have what the page shows of it.
- `src-tauri/src/libraries.rs` lists the libraries of a project, `places.rs` knows where KiCad has them, `index.rs` keeps what is in them
  for the next start, and `find.rs` searches it. `fetch.rs` gets KiCad's for those without it. For a newer version of them, change the
  numbers at its top, and run `cargo test -- --ignored kicads_libraries_are_still_what_they_were`, which says the digest. `src-tauri/kicad/src/part.rs` takes a part out of one, as KiCad places it.
- `src-tauri/src/parts.rs` opens and saves what is in the symbol editor. `symbol.rs`, `pins.rs` and `stock.rs` in `src-tauri/kicad/src` read and
  write a symbol, understand a table of pins, and put a symbol into its library and the sheets. `src/symbol.ts` and `src/shapes.ts` have
  the editor's logic, and `src/ui/editor.ts` its window.
- `src-tauri/src/footprints.rs` does the same for footprints. In `src-tauri/kicad/src`, `footprint.rs` reads and writes one, `package.rs`
  makes one from measurements, and `check.rs` says what is probably wrong with it. `src/footprint.ts` has the logic,
  `src/ui/footprint-editor.ts` what is in the same window, and `src/ui/measures.ts` the form for measurements.
- `src-tauri/src/renew.rs` compares the parts of a design with their libraries, updates and swaps them. In `src-tauri/kicad/src`,
  `compare.rs` says what differs and `update.rs` changes it. `src/renew.ts` has the page's logic, and `src/ui/renew.ts` the window.
- `src-tauri/src/jobview.rs`, `src/jobview.ts` and `src/ui/jobview.ts` show which part a component is in JobView.
- `src/project.ts` puts a project together, `src/scene.ts` draws it, `src/pick.ts` knows what was clicked or is in
  a box, and `src/joined.ts` what is connected. `src/grid.ts` has the grid and the places to snap to. An edit has only
  what it touched read, drawn and, through `src/where.ts`, found anew. The rest stays the same objects.
- `src/ui/` has what is on the page: the drawings' layout, layers, the details of what is selected, the search box, tabs,
  folders and links, and the commands. They go by `src/ui/shown.ts`, and the files beside `ui/` don't know about them.
- `src/kiviewer/` reads KiCad's files. It comes from KiViewer: see its [README](src/kiviewer/README.md).
- `examples/night-light` is a made-up board that the tests use, with its own libraries. It has a sheet that is used twice, a part in three units, and pads that are custom, cut, slanted or beside their hole.
- `examples/test-card` is another, with every kind of dimension, tables, boxes with text, pictures, and pads and vias with their own copper on each layer.

[CONTRIBUTING.md](CONTRIBUTING.md) has how to send a change, and how a release is made.

## Licence

MIT: [LICENSE](LICENSE). The code in `src/kiviewer` is © 2026 Sainsbury Wellcome Centre, under
[BSD-3-Clause](src/kiviewer/LICENSE). The letters in it are KiCad's stroke font, in the public domain (CC0).
