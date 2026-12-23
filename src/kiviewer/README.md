# From KiViewer

The files in this folder read and draw KiCad boards and schematics. They come from
[KiViewer](https://github.com/SainsburyWellcomeCentre/KiViewer), commit
`17d0ef845af5e380033f605753ce4a62f0311b76` (16 December 2026), and stay under its licence, BSD-3-Clause:
[LICENSE](LICENSE). Only what BoardView needs was taken. The first commit of this repository has the files as they
were there, so `git log -p src/kiviewer` shows every change since.

Tables, boxes with text, dimensions and pictures are BoardView's own: `src/boxes.ts`, `src/dimension.ts` and
`src/picture.ts`.
