//! Names of files and directories in an export.
//!
//! Titles and folder names are whatever people typed. On the disk of whoever
//! unpacks the export they must not lead anywhere else, must not hide what
//! they are, and have to be possible on Windows, too.

use std::collections::{HashMap, HashSet};

/// In characters. Folders nest, and some programs give up at 260 in total.
const MAX_LENGTH: usize = 80;

/// One harmless path segment that still resembles `name`.
fn safe(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter_map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => Some('_'),
            // Invisible, or changing the direction of what follows:
            // "invoice<U+202E>fdp.exe" looks like "invoiceexe.pdf".
            '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{2069}'
            | '\u{61c}'
            | '\u{feff}' => None,
            c if c.is_control() => Some(' '),
            c => Some(c),
        })
        .collect();
    let edge = |c: char| c == '.' || c.is_whitespace();
    let short: String = cleaned
        .trim_matches(edge)
        .chars()
        .take(MAX_LENGTH)
        .collect();
    let name = short.trim_end_matches(edge);
    let base = name.split('.').next().unwrap_or("").trim_end();
    let reserved = ["CON", "PRN", "AUX", "NUL"]
        .iter()
        .any(|device| base.eq_ignore_ascii_case(device))
        || (base.chars().count() == 4
            && ["COM", "LPT"].iter().any(|port| {
                base.get(..3)
                    .is_some_and(|start| start.eq_ignore_ascii_case(port))
            })
            && base.ends_with(|c: char| c.is_ascii_digit() || "¹²³".contains(c)));
    match name {
        "" => "_".into(),
        name if reserved => format!("_{name}"),
        name => name.into(),
    }
}

/// Hands out every path only once, also where upper and lower case are the
/// same.
#[derive(Default)]
pub(super) struct Names {
    taken: HashSet<String>,
    /// The directories of folders of Strata.
    folders: HashMap<String, String>,
}

impl Names {
    /// A new path below `dir` for something called `name`.
    pub fn unique(&mut self, dir: &str, name: &str) -> String {
        let name = safe(name);
        let mut path = format!("{dir}/{name}");
        for n in 2.. {
            if self.taken.insert(path.to_lowercase()) {
                break;
            }
            path = format!("{dir}/{name} ({n})");
        }
        path
    }

    /// The directory for a folder of Strata, always the same one.
    pub fn folder(&mut self, root: &str, folder: &str) -> String {
        if let Some(dir) = self.folders.get(folder) {
            return dir.clone();
        }
        let above = match crate::access::parent(folder) {
            Some(parent) => self.folder(root, parent),
            None => root.to_owned(),
        };
        let name = folder.rsplit('/').next().unwrap_or(folder);
        let dir = self.unique(&above, name);
        self.folders.insert(folder.to_owned(), dir.clone());
        dir
    }
}

/// The usual ending for a kind of file, or none that makes anything run.
pub(super) fn extension(content_type: &str) -> &'static str {
    let essence = content_type.split(';').next().unwrap_or("").trim();
    match essence.to_ascii_lowercase().as_str() {
        "application/pdf" => "pdf",
        "application/json" => "json",
        "application/xml" | "text/xml" => "xml",
        "application/zip" => "zip",
        "application/msword" => "doc",
        "application/vnd.ms-excel" => "xls",
        "application/vnd.ms-powerpoint" => "ppt",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => "docx",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => "xlsx",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation" => "pptx",
        "application/vnd.oasis.opendocument.text" => "odt",
        "application/vnd.oasis.opendocument.spreadsheet" => "ods",
        "application/vnd.oasis.opendocument.presentation" => "odp",
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/tiff" => "tiff",
        "image/bmp" => "bmp",
        "message/rfc822" => "eml",
        "text/csv" => "csv",
        "text/html" => "html",
        "text/markdown" => "md",
        "text/plain" => "txt",
        "text/rtf" | "application/rtf" => "rtf",
        _ => "bin",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_stay_in_their_place() {
        for (given, expected) in [
            ("Invoice 2027/01", "Invoice 2027_01"),
            ("../../etc/passwd", "_.._etc_passwd"),
            ("..", "_"),
            ("", "_"),
            ("C:\\Windows", "C__Windows"),
            ("ends with dots. . ", "ends with dots"),
            ("line\nbreak\0", "line break"),
            ("invoice\u{202e}fdp.exe", "invoicefdp.exe"),
            ("con", "_con"),
            ("NUL.txt", "_NUL.txt"),
            ("com1", "_com1"),
            ("Contract", "Contract"),
            ("Übergabe – Müller & Söhne", "Übergabe – Müller & Söhne"),
        ] {
            assert_eq!(safe(given), expected, "{given:?}");
        }
        assert_eq!(safe(&"ä".repeat(300)).chars().count(), MAX_LENGTH);
    }

    #[test]
    fn nothing_gets_the_same_name() {
        let mut names = Names::default();
        let folder = names.folder("documents", "/a/b");
        assert_eq!(folder, "documents/a/b");
        assert_eq!(names.folder("documents", "/a/b"), folder);
        // Different in Strata, the same on many disks.
        assert_eq!(names.folder("documents", "/A"), "documents/A (2)");
        assert_eq!(names.folder("documents", "/a/b?"), "documents/a/b_");
        assert_eq!(names.unique("documents/a", "B"), "documents/a/B (2)");
        assert_eq!(names.unique("documents/a", "b"), "documents/a/b (3)");
    }
}
