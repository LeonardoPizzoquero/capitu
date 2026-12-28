//! The `capitu` command.
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::{File, Page, Paper, pages, pdf, read_with};

const HELP: &str = "\
Puts a whole file on a printed page or a screen, and reads it back from a phone photo.

Usage:
  capitu write FILE [options]        make the pages
  capitu read PHOTO... [-o OUTPUT]   get the file back from JPEG or PNG photos, in any order

Options of write:
  -o, --output PATH      where to save: .pdf for paper (default), .png for one picture per page
      --paper SIZE       a4 (default), letter, or WIDTHxHEIGHT in millimetres
      --dpi N            dots per inch of the printer (default 600)
      --dots N           printer dots on the side of a cell (default 4); more is easier to read and holds less
      --screen WxH       a page for a screen of this size instead of paper, one point per cell
      --protection N     percent of each page kept for repairs, from 10 to 80 (default 40)
  -f, --force            replace a file that is already there
  -h, --help             this text
  -V, --version          the version
";

struct Options {
    output: Option<PathBuf>,
    paper: Paper,
    screen: Option<(usize, usize)>,
    protection: f64,
    force: bool,
    inputs: Vec<PathBuf>,
}

fn pair<T: std::str::FromStr>(text: &str) -> Option<(T, T)> {
    let (a, b) = text.split_once(['x', 'X'])?;
    Some((a.parse().ok()?, b.parse().ok()?))
}

fn parse(arguments: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut options = Options {
        output: None,
        paper: Paper::default(),
        screen: None,
        protection: 0.4,
        force: false,
        inputs: Vec::new(),
    };
    let mut arguments = arguments;
    while let Some(argument) = arguments.next() {
        let mut value = || arguments.next().ok_or(format!("{argument} needs a value"));
        let bad = |value: &str| format!("{argument}: cannot use '{value}'");
        match argument.as_str() {
            "-o" | "--output" => options.output = Some(value()?.into()),
            "--paper" => {
                let text = value()?;
                (options.paper.width, options.paper.height) = match text.to_lowercase().as_str() {
                    "a4" => (210.0, 297.0),
                    "letter" => (215.9, 279.4),
                    _ => pair::<f64>(&text)
                        .filter(|p| p.0.min(p.1) >= 40.0 && p.0.max(p.1) <= 2000.0)
                        .ok_or(bad(&text))?,
                };
            }
            "--dpi" => {
                let text = value()?;
                options.paper.dpi = text.parse().ok().filter(|n| (72..=4800).contains(n)).ok_or(bad(&text))?;
            }
            "--dots" => {
                let text = value()?;
                options.paper.dots = text.parse().ok().filter(|n| (1..=100).contains(n)).ok_or(bad(&text))?;
            }
            "--screen" => {
                let text = value()?;
                options.screen = Some(pair::<usize>(&text).filter(|p| p.0.max(p.1) <= 8192).ok_or(bad(&text))?);
            }
            "--protection" => {
                let text = value()?;
                let percent: f64 = text.trim_end_matches('%').parse().map_err(|_| bad(&text))?;
                options.protection = Some(percent / 100.0).filter(|p| (0.1..=0.8).contains(p)).ok_or(bad(&text))?;
            }
            "-f" | "--force" => options.force = true,
            text if text.starts_with('-') && text.len() > 1 => return Err(format!("unknown option {text}")),
            text => options.inputs.push(text.into()),
        }
    }
    Ok(options)
}

fn save(path: &Path, bytes: &[u8], force: bool) -> Result<(), String> {
    let mut how = std::fs::OpenOptions::new();
    how.write(true);
    if force {
        how.create(true).truncate(true)
    } else {
        how.create_new(true)
    };
    how.open(path).and_then(|mut file| file.write_all(bytes)).map_err(|e| {
        let hint = if e.kind() == std::io::ErrorKind::AlreadyExists { "; use --force to replace it" } else { "" };
        format!("{}: {e}{hint}", path.display())
    })
}

fn size(bytes: usize) -> String {
    if bytes < 1000 { format!("{bytes} bytes") } else { format!("{:.1} KB", bytes as f64 / 1000.0) }
}

fn write(options: &Options, out: &mut dyn Write) -> Result<(), String> {
    let [input] = options.inputs.as_slice() else { return Err("write needs one file".into()) };
    let data = std::fs::read(input).map_err(|e| format!("{}: {e}", input.display()))?;
    let name = input.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let paper = options.paper;
    let (wide, high) = options.screen.unwrap_or_else(|| paper.cells());
    let made = pages(&File { name: name.clone(), data: data.clone() }, wide, high, options.protection)
        .map_err(|e| e.to_string())?;
    let kind = if options.screen.is_some() { "png" } else { "pdf" };
    let path = options.output.clone().unwrap_or_else(|| PathBuf::from(format!("{name}.{kind}")));
    let mut saved = Vec::new();
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")) {
        if options.screen.is_some() {
            return Err("a page for a screen is a .png".into());
        }
        let footer = format!("{name}   {}   read with capitu: github.com/LeonardoPizzoquero/capitu", size(data.len()));
        save(&path, &pdf(&made, (paper.width, paper.height), paper.dots, paper.dpi, &footer), options.force)?;
        saved.push(path);
    } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")) {
        for page in &made {
            let path = if made.len() == 1 { path.clone() } else { numbered(&path, page) };
            let picture =
                if options.screen.is_some() { page.png(1, None) } else { page.png(paper.dots, Some(paper.dpi)) };
            save(&path, &picture, options.force)?;
            saved.push(path);
        }
    } else {
        return Err(format!("{}: the output must end in .pdf or .png", path.display()));
    }
    let count = if made.len() == 1 { "1 page".into() } else { format!("{} pages", made.len()) };
    let _ = writeln!(out, "{name}: {} on {count}", size(data.len()));
    for path in saved {
        let _ = writeln!(out, "saved {}", path.display());
    }
    Ok(())
}

fn numbered(path: &Path, page: &Page) -> PathBuf {
    let digits = page.of.to_string().len();
    path.with_file_name(format!(
        "{}-{:0digits$}.png",
        path.file_stem().unwrap_or_default().to_string_lossy(),
        page.number
    ))
}

fn read(options: &Options, out: &mut dyn Write) -> Result<(), String> {
    if options.inputs.is_empty() {
        return Err("read needs at least one photo".into());
    }
    let mut photos = Vec::new();
    for path in &options.inputs {
        photos.push(std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?);
    }
    let file = read_with(&photos, |k, result| {
        let name = options.inputs[k].display();
        let _ = match result {
            Ok(r) => writeln!(
                out,
                "{name}: page {} of {}, about {:.1}% of the cells read wrong",
                r.page,
                r.of,
                r.wrong * 100.0
            ),
            Err(e) => writeln!(out, "{name}: {e}"),
        };
    })
    .map_err(|e| e.to_string())?;
    let name = if file.name.is_empty() { "file.bin" } else { &file.name };
    let path = options.output.clone().unwrap_or_else(|| PathBuf::from(name));
    save(&path, &file.data, options.force)?;
    let _ = writeln!(out, "saved {}: {}, checksum right", path.display(), size(file.data.len()));
    Ok(())
}

/// Runs the command and returns its exit code: 0 for success, 1 for a failure, 2 for wrong arguments.
pub fn run(arguments: impl IntoIterator<Item = String>, out: &mut dyn Write, errors: &mut dyn Write) -> u8 {
    let mut arguments = arguments.into_iter().peekable();
    let command = arguments.next().unwrap_or_default();
    let rest: Vec<String> = arguments.collect();
    if matches!(command.as_str(), "-h" | "--help" | "help") || rest.iter().any(|a| a == "-h" || a == "--help") {
        let _ = write!(out, "{HELP}");
        return 0;
    }
    if matches!(command.as_str(), "-V" | "--version") {
        let _ = writeln!(out, "capitu {}", env!("CARGO_PKG_VERSION"));
        return 0;
    }
    let action = match command.as_str() {
        "write" => write,
        "read" => read,
        _ => {
            let _ = write!(errors, "{HELP}");
            return 2;
        }
    };
    let options = match parse(rest.into_iter()) {
        Ok(options) => options,
        Err(why) => {
            let _ = writeln!(errors, "capitu: {why}");
            return 2;
        }
    };
    match action(&options, out) {
        Ok(()) => 0,
        Err(why) => {
            let _ = writeln!(errors, "capitu: {why}");
            1
        }
    }
}
