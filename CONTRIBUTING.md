# Contributing

Bug reports, ideas and pull requests are welcome. For anything bigger than a fix, open an
issue first, so that we can agree on the approach before you put work into it.

## Reporting a bug

Say what you did, what you expected and what happened, with your system and its version. Issues
are public: don't attach files that you may not share. If a board or a sheet looks
different from KiCad, attach a small one that shows it, and a picture of it in KiCad.

Security problems: see [SECURITY.md](SECURITY.md).

## Set-up

You need macOS with the Xcode command line tools and [Devbox](https://www.jetify.com/devbox),
which brings the right versions of Node and Rust.

```sh
git clone https://github.com/danielfoord/boardview.git
cd boardview
devbox run test     # the first run also installs everything
devbox run dev      # the app, reloading as you edit
```

The [README](README.md#work-on-it) has a map of the source.

## Pull requests

- Branch off `main`, and keep to one change per pull request.
- Run `devbox run test` before you push. GitHub only runs the tests, on Linux: macOS and Windows have their turn
  every Monday and at a release. After a change to how releases are made, start the Release workflow by hand on your branch.
- Add tests for logic. Tests sit next to the code: `*.test.ts` for the page, `mod tests` in Rust.
  What a click, a key or the pointer does is logic too: it belongs in a file outside `src/ui`, such as
  `src/mover.ts`, which gets what it needs of the window. `src/ui` draws, and passes events on.
  `src/example.test.ts` reads the made-up board in `examples/night-light`.
- For changes to the interface, add screenshots in the light and the dark theme.
- Colours are variables at the top of `src/styles.css`, the same as StepView's.
- A KiCad file is only written when the user saves, and only by `src-tauri/src/save.rs`. A new project is the one exception:
  `src-tauri/src/create.rs` makes it at once, and never writes over a file. Nothing sends one anywhere, and nothing writes
  to a JobView project.
- Every edit is made by the library in `src-tauri/kicad`, inside `Project::change`. That gives it undo, saving and
  recovery. The page only asks for edits and follows what comes back.
- What that library writes has to be what KiCad would write. `npm run referee` has KiCad judge it, if
  KiCad 10 is installed. It also places some parts of each of KiCad's own libraries. GitHub does the
  same for pull requests that touch the library, and with all of KiCad's demos every Monday. A new kind
  of edit goes into `scripts/referee.py` and `src-tauri/kicad/examples/referee.rs`, so that KiCad makes
  it too.
- What is connected on a sheet has to be what KiCad takes to be connected. `scripts/wires.mjs` draws, drags and deletes wires
  and buses and places labels with the page's own code, and `npm run referee` compares the nets after each step. A new way to connect
  something goes in there.
- What is drawn has to match KiCad: compare with `kicad-cli pcb export svg` and `kicad-cli sch export svg`.
- Titles follow [Conventional Commits](https://www.conventionalcommits.org), such as
  `feat: export the parts list` or `fix: keep the zoom when a file reloads`. Pull requests are
  squashed, so the title becomes the commit.
- No real boards in the repository, only ones made up for it.

## Releasing

For maintainers. Versions follow [Semantic Versioning](https://semver.org).

Once, before the first release: `devbox run update-key`. It makes the key that updates are signed with, gives it to
GitHub as a secret, and writes its public half to `src-tauri/tauri.conf.json`, to be merged. **Keep the key and its
password somewhere safe outside GitHub.** Installed apps accept nothing else, so if it is lost, everyone has to
install the next version by hand. Without a key no release is made.

If a release fails with "Wrong password for that key", run `devbox run update-password`. It tries the password on the
key, then gives GitHub both again.

To release, press **Run workflow** on [the Release page](https://github.com/danielfoord/boardview/actions/workflows/release.yml),
or run `devbox run release`. That is all. GitHub then:

1. takes the next version from the titles of the merged pull requests: a `feat` makes 0.3.0 of 0.2.0, a `fix` makes
   0.2.1. `devbox run changelog` shows beforehand which version that is, and what is new in it;
2. tests and builds the app for macOS, Windows and Linux, and starts each one;
3. publishes the release with its tag, files, checksums and what is new. Installed apps then offer it.

If anything fails, nothing is published. Run the failed jobs again, or fix the problem and press the button again.

For another version, such as 1.0.0, fill it in, or run `devbox run release 1.0.0`. **Only try it** builds everything
and publishes nothing: use that for a change to how releases are made. The version in the repository stays 0.0.0.

By contributing you agree that your work is under the [MIT licence](LICENSE) of the project.
