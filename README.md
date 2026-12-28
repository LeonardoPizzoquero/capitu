# capitu

Puts a whole file on a printed page or a screen, and reads it back from a phone photo.

Named after Capitu, of *Dom Casmurro* by Machado de Assis, the first book it kept.

*[Português](README.pt-BR.md)*

```console
$ capitu write dom-casmurro.txt --protection 35
dom-casmurro.txt: 389.5 KB on 1 page
saved dom-casmurro.txt.pdf

$ capitu read photo.jpg
photo.jpg: page 1 of 1, about 1.2% of the cells read wrong
saved dom-casmurro.txt: 389.5 KB, checksum right
```

(This photo is a simulation of a printed page.)

The page is a grid of black and white cells. A file that does not fit on one page continues on the next. What comes back is the same
file, byte for byte, or an error: each page and the whole file have a checksum.

## Status

| Test | Result |
|---|---|
| A novel of 389,465 bytes on a 1920 × 1080 screen, five hand-held photos (Galaxy S24+, curved monitor) | recovered from each of the 5 photos, 2.5% to 6.4% of the cells read wrong |
| The same novel on one A4 page, cells of 0.17 mm and of 0.13 mm | **simulated print and photo only** |
| A page printed on real paper | not tested yet |

Each photo was read alone, with no change to the program after the photos were taken. An earlier layout of the page was also recovered
from each of four photos; the program was changed once after the first look at those, to follow the curve of the monitor.

## Use

Download the program for Windows, Linux or macOS from the [releases](https://github.com/LeonardoPizzoquero/capitu/releases), or build it with Rust 1.88 or newer:

```sh
cargo install --git https://github.com/LeonardoPizzoquero/capitu
```

```sh
capitu write FILE                      # FILE.pdf, A4, cells of 4 dots at 600 dpi
capitu write FILE --dots 5             # larger cells: easier to read, holds less
capitu write FILE --screen 1920x1080   # FILE.png for a screen
capitu read PHOTO...                   # JPEG or PNG, in any order
```

Print at 100%, without "fit to page". Take the photo from above, with the four corner marks in the picture, and send the original
file: messaging apps shrink photos. Several photos of the same page help each other.

As a Rust library:

```rust
use capitu::{File, pages, read};

let file = File { name: "note.txt".into(), data: b"hello".to_vec() };
let pages = pages(&file, 1920, 1080, 0.4)?;
let picture = pages[0].png(1, None);
assert_eq!(read(&[picture])?, file);
```

## How much fits

One A4 page at 600 dpi, after compression, with 35% of the page kept for repairs:

| Cell | Bytes per page |
|---|---|
| 0.13 mm (`--dots 3`) | 222,389 |
| 0.17 mm (`--dots 4`, default) | 123,735 |
| 0.21 mm (`--dots 5`) | 78,620 |
| 0.25 mm (`--dots 6`) | 50,165 |

Text compresses to about a quarter: the novel above takes 106,818 bytes.

## How it works

1. The file is compressed with PPMd, which is strong on text.
2. An irregular repeat-accumulate code adds protection over the whole page, so a stain costs a little everywhere instead of
   everything in one place.
3. To read, the program finds the corner marks and the label beside them, then walks from one known tile to the next, so the page
   may be curved.
4. The camera mixes each cell with its neighbours. The known tiles teach how to take them apart, for each part of the page.
5. The repair works with how sure each cell is, not with plain zeros and ones.

## Limits

- HEIC photos are not read; save them as JPEG.
- All four corner marks must be in the photo.
- Not encrypted: anyone with the page and this program can read the file.
- Before you rely on a printed page, read it back once.

## Related work

[paper-optical-backup](https://github.com/CorvinYu/paper-optical-backup) uses QR codes and works with phones,
[paperback.rs](https://github.com/J0s3f/paperback.rs) and [optar](https://github.com/mezinster/optar) are made for scanners.

MIT license.
