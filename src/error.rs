//! What can go wrong.
use std::fmt;

/// Why a file could not become pages, or a photo could not become a file.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Error {
    /// The page is too small to hold anything.
    PageTooSmall,
    /// The file needs more pages than one set can have.
    FileTooBig,
    /// The picture could not be opened.
    BadPicture(String),
    /// Fewer than four corner marks were found in the photo.
    NoCorners(usize),
    /// The corner marks were found, but not what is written beside them.
    NoLabel,
    /// The cells of the page could not be lined up with the photo.
    NoGrid,
    /// Too many cells were read wrong to repair the page.
    TooManyErrors {
        /// Number of the page, from 1.
        page: usize,
        /// How much of the page was legible, from 0 to 1.
        legible: f32,
        /// How much had to be.
        needed: f32,
    },
    /// The photos belong to different files.
    MixedFiles,
    /// These pages, counted from 1, are not in the photos.
    MissingPages(Vec<usize>),
    /// All pages were read, but the file does not match its checksum.
    BadChecksum,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PageTooSmall => write!(f, "the page is too small"),
            Self::FileTooBig => write!(f, "the file needs too many pages"),
            Self::BadPicture(why) => write!(f, "the picture cannot be opened: {why}"),
            Self::NoCorners(found) => {
                write!(f, "found {found} of the 4 corner marks; all of them must be in the photo")
            }
            Self::NoLabel => {
                write!(f, "the corner marks are there, but the text beside them is not legible; try a sharper photo")
            }
            Self::NoGrid => {
                write!(f, "the page could not be lined up with the photo; try a flatter page or a sharper photo")
            }
            Self::TooManyErrors { page, legible, needed } => write!(
                f,
                "page {page} is not legible enough: {:.0}% where {:.0}% is needed; try a closer or sharper photo",
                legible * 100.0,
                needed * 100.0
            ),
            Self::MixedFiles => write!(f, "the photos belong to different files"),
            Self::MissingPages(pages) => {
                let list: Vec<String> = pages.iter().map(ToString::to_string).collect();
                write!(f, "missing pages: {}", list.join(", "))
            }
            Self::BadChecksum => write!(f, "the file does not match its checksum"),
        }
    }
}

impl std::error::Error for Error {}
