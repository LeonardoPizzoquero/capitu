---
name: capitu
description: Put a file on a printed page or a screen as black and white cells and read it back from phone photos. Use when someone wants a paper backup of a file, to move a file by photo, or has a photo of an capitu page to read.
---

# capitu

1. Make the pages: `capitu write FILE` saves a PDF for A4 paper. For a screen: `capitu write FILE --screen 1920x1080` saves a PNG;
   use the real size of the screen and show it without scaling.
2. Tell the person to print at 100%, without "fit to page", and to photograph each page from above with the four corner marks visible.
3. Ask for the original photos. Messaging apps shrink them unless they are sent as a document.
4. Read: `capitu read PHOTO...`. Exit code 0 means that the file is identical, checked by checksum.

If reading fails: a sharper or closer photo, or several photos of the same page in one command. If it still fails, print again with
`--dots 5` or `--dots 6`. HEIC must be saved as JPEG first. Pages are not encrypted: warn before printing secrets.
