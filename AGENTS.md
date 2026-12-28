# AGENTS.md

Guidance for AI coding agents (and humans) working **on** this repository.
To **use** capitu as a tool, read [`llms.txt`](llms.txt) and the [skill](skills/capitu/SKILL.md).

## Project in one paragraph

capitu turns a file into pages of black and white cells, for paper (PDF) or a screen (PNG), and turns photos of those pages back into
the file. It is a Rust library with a command.

## Checks (all must pass before a commit)

| Command | What it checks |
|---|---|
| `cargo fmt --all --check` | formatting |
| `cargo clippy --all-targets -- -D warnings` | lint |
| `cargo test --release` | tests, with a made-up camera; without `--release` they are slow |

On Windows, set `CARGO_TARGET_DIR` to a short path if the linker cannot open a file.

## Layout

| Path | Contents |
|---|---|
| `src/lib.rs` | public API: `pages`, `read`, `Paper` |
| `src/layout.rs` | the format: tiles, marks, labels, pilots, order of the bits |
| `src/random.rs` | the random numbers of the format |
| `src/pack.rs` | name, checksum and compression |
| `src/repair.rs` | error correction |
| `src/page.rs` | cells, PNG and PDF |
| `src/picture.rs` | opening a photo, blur, light |
| `src/find.rs` | corner marks, label, and where each cell is |
| `src/read.rs` | from points of the photo to how sure each cell is |
| `src/algebra.rs` | small systems of equations |
| `src/cli.rs` | the command |
| `tests/photos.rs` | whole journeys with the made-up camera |

## Conventions

- **Old pages must stay readable.** Anything in `layout.rs`, `random.rs`, `pack.rs` or the graph in `repair.rs` is part of the format. A
  change there needs a new version in the label, and the old one must still be read.
- **Never return a wrong file.** The checksums decide; a page that fails them is an error.
- **A simulation is not a result.** Say so wherever a number comes from the made-up camera.
- English in code and documentation; `README.pt-BR.md` mirrors `README.md`. Conventional Commits.

## Definition of done

1. All checks pass. 2. New behaviour has tests; fixes have a regression test. 3. README (both languages), `llms.txt` and the skill are
updated if the command or the API changed.
