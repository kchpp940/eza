// SPDX-FileCopyrightText: 2024 Christina Sørensen
// SPDX-License-Identifier: EUPL-1.2
//
// SPDX-FileCopyrightText: 2023-2024 Christina Sørensen, eza contributors
// SPDX-FileCopyrightText: 2014 Benjamin Sago
// SPDX-License-Identifier: MIT
//! The **Summary** output view displays a directory health summary.
//!
//! It shows statistics about the directory contents, including:
//! - File/directory counts
//! - Hidden items count
//! - Largest files
//! - Most recently modified items
//! - Symbolic links (including broken ones)
//! - Permission anomalies
//! - Top extensions by count/size

use std::collections::HashMap;
use std::io::{self, Write};

use chrono::NaiveDateTime;
use nu_ansi_term::{AnsiStrings as ANSIStrings, Style};

use crate::fs::filter::FileFilter;
use crate::fs::{Dir, File, FileTarget};
use crate::output::file_name::Options as FileStyle;
use crate::theme::Theme;

#[derive(PartialEq, Eq, Debug, Clone, Default)]
pub struct Options {
    #[allow(dead_code)]
    pub show_details: bool,
    pub top_extensions: usize,
}

impl Options {
    #[must_use]
    pub fn new() -> Self {
        Self {
            show_details: false,
            top_extensions: 5,
        }
    }
}

#[derive(PartialEq, Debug, Clone, Default)]
pub struct SummaryStats {
    pub total_files: usize,
    pub total_dirs: usize,
    pub hidden_files: usize,
    pub hidden_dirs: usize,
    pub symlinks: usize,
    pub broken_symlinks: usize,
    pub permission_errors: Vec<(String, String)>,
    pub largest_entries: Vec<LargestEntry>,
    pub newest_entries: Vec<NewestEntry>,
    pub oldest_entries: Vec<OldestEntry>,
    pub extensions: HashMap<String, (usize, u64)>,
    pub total_size: u64,
}

#[derive(PartialEq, Debug, Clone)]
pub struct LargestEntry {
    pub name: String,
    pub size: u64,
}

#[derive(PartialEq, Debug, Clone)]
pub struct NewestEntry {
    pub name: String,
    pub modified: Option<NaiveDateTime>,
}

#[derive(PartialEq, Debug, Clone)]
pub struct OldestEntry {
    pub name: String,
    pub modified: Option<NaiveDateTime>,
}

pub trait SummaryEntry {
    fn name(&self) -> &str;
    fn ext(&self) -> Option<&str>;
    fn is_directory(&self) -> bool;
    fn is_file(&self) -> bool;
    fn is_link(&self) -> bool;
    fn is_broken_link(&self) -> bool;
    fn has_metadata_error(&self) -> bool;
    fn metadata_error_msg(&self) -> Option<String>;
    fn length(&self) -> u64;
    fn modified_time(&self) -> Option<NaiveDateTime>;
}

impl SummaryStats {
    #[must_use]
    pub fn new() -> Self {
        Self {
            total_files: 0,
            total_dirs: 0,
            hidden_files: 0,
            hidden_dirs: 0,
            symlinks: 0,
            broken_symlinks: 0,
            permission_errors: Vec::new(),
            largest_entries: Vec::new(),
            newest_entries: Vec::new(),
            oldest_entries: Vec::new(),
            extensions: HashMap::new(),
            total_size: 0,
        }
    }
}

pub fn collect_summary_stats<'a, E: SummaryEntry + 'a>(
    entries: impl IntoIterator<Item = &'a E>,
    max_tracked: usize,
) -> SummaryStats {
    let mut stats = SummaryStats::new();

    for entry in entries {
        let is_hidden = entry.name().starts_with('.');

        if entry.is_directory() {
            stats.total_dirs += 1;
            if is_hidden {
                stats.hidden_dirs += 1;
            }
        } else if entry.is_file() {
            stats.total_files += 1;
            if is_hidden {
                stats.hidden_files += 1;
            }

            let size = entry.length();
            stats.total_size += size;

            if stats.largest_entries.len() < max_tracked {
                stats.largest_entries.push(LargestEntry {
                    name: entry.name().to_string(),
                    size,
                });
                stats
                    .largest_entries
                    .sort_by(|a, b| b.size.cmp(&a.size));
            } else if size > stats.largest_entries.last().unwrap().size {
                stats.largest_entries.pop();
                stats.largest_entries.push(LargestEntry {
                    name: entry.name().to_string(),
                    size,
                });
                stats
                    .largest_entries
                    .sort_by(|a, b| b.size.cmp(&a.size));
            }

            if let Some(ext) = entry.ext() {
                let entry_stat = stats.extensions.entry(ext.to_string()).or_insert((0, 0));
                entry_stat.0 += 1;
                entry_stat.1 += size;
            }
        }

        if entry.is_link() {
            stats.symlinks += 1;
            if entry.is_broken_link() {
                stats.broken_symlinks += 1;
            }
        }

        if entry.has_metadata_error() {
            if let Some(msg) = entry.metadata_error_msg() {
                stats
                    .permission_errors
                    .push((entry.name().to_string(), msg));
            }
        }

        if let Some(mtime) = entry.modified_time() {
            if stats.newest_entries.len() < max_tracked {
                stats.newest_entries.push(NewestEntry {
                    name: entry.name().to_string(),
                    modified: Some(mtime),
                });
                stats
                    .newest_entries
                    .sort_by(|a, b| b.modified.cmp(&a.modified));
            } else if Some(mtime) > stats.newest_entries.last().unwrap().modified {
                stats.newest_entries.pop();
                stats.newest_entries.push(NewestEntry {
                    name: entry.name().to_string(),
                    modified: Some(mtime),
                });
                stats
                    .newest_entries
                    .sort_by(|a, b| b.modified.cmp(&a.modified));
            }

            if stats.oldest_entries.len() < max_tracked {
                stats.oldest_entries.push(OldestEntry {
                    name: entry.name().to_string(),
                    modified: Some(mtime),
                });
                stats
                    .oldest_entries
                    .sort_by(|a, b| a.modified.cmp(&b.modified));
            } else if Some(mtime) < stats.oldest_entries.last().unwrap().modified {
                stats.oldest_entries.pop();
                stats.oldest_entries.push(OldestEntry {
                    name: entry.name().to_string(),
                    modified: Some(mtime),
                });
                stats
                    .oldest_entries
                    .sort_by(|a, b| a.modified.cmp(&b.modified));
            }
        }
    }

    stats
}

impl<'a> SummaryEntry for File<'a> {
    fn name(&self) -> &str {
        &self.name
    }

    fn ext(&self) -> Option<&str> {
        self.ext.as_deref()
    }

    fn is_directory(&self) -> bool {
        self.is_directory()
    }

    fn is_file(&self) -> bool {
        self.is_file()
    }

    fn is_link(&self) -> bool {
        self.is_link()
    }

    fn is_broken_link(&self) -> bool {
        matches!(self.link_target(), FileTarget::Broken(_) | FileTarget::Err(_))
    }

    fn has_metadata_error(&self) -> bool {
        self.metadata().is_err()
    }

    fn metadata_error_msg(&self) -> Option<String> {
        self.metadata().err().map(|e| e.to_string())
    }

    fn length(&self) -> u64 {
        self.length()
    }

    fn modified_time(&self) -> Option<NaiveDateTime> {
        self.modified_time()
    }
}

pub struct Render<'a> {
    pub dir: Option<&'a Dir>,
    pub files: Vec<File<'a>>,
    pub theme: &'a Theme,
    pub file_style: &'a FileStyle,
    pub opts: &'a Options,
    pub filter: &'a FileFilter,
}

impl<'a> Render<'a> {
    pub fn render<W: Write>(self, w: &mut W) -> io::Result<()> {
        let stats = collect_summary_stats(&self.files, 10);
        self.render_summary(w, &stats)
    }

    fn render_summary<W: Write>(&self, w: &mut W, stats: &SummaryStats) -> io::Result<()> {
        let label_style = self.theme.ui.punctuation.unwrap_or_default();
        let value_style = Style::default();
        let header_style = self.theme.ui.header.unwrap_or_default().bold();
        let warning_style = self.theme.broken_symlink();
        let success_style = self.theme.ui.file_type.unwrap_or_default().image;

        writeln!(w, "{}", header_style.paint("📁 Directory Health Summary"))?;
        writeln!(w)?;

        self.render_section_header(w, "Overview", label_style)?;

        self.render_stat(
            w,
            "Files",
            &format!("{}", stats.total_files),
            label_style,
            value_style,
        )?;
        self.render_stat(
            w,
            "Directories",
            &format!("{}", stats.total_dirs),
            label_style,
            value_style,
        )?;
        self.render_stat(
            w,
            "Total items",
            &format!("{}", stats.total_files + stats.total_dirs),
            label_style,
            value_style,
        )?;
        self.render_stat(
            w,
            "Total size",
            &format_size(stats.total_size),
            label_style,
            value_style,
        )?;

        writeln!(w)?;
        self.render_section_header(w, "Hidden Items", label_style)?;

        let hidden_total = stats.hidden_files + stats.hidden_dirs;
        self.render_stat(
            w,
            "Hidden files",
            &format!("{}", stats.hidden_files),
            label_style,
            value_style,
        )?;
        self.render_stat(
            w,
            "Hidden dirs",
            &format!("{}", stats.hidden_dirs),
            label_style,
            value_style,
        )?;
        self.render_stat(
            w,
            "Total hidden",
            &format!("{}", hidden_total),
            label_style,
            value_style,
        )?;

        writeln!(w)?;
        self.render_section_header(w, "Symbolic Links", label_style)?;

        self.render_stat(
            w,
            "Total symlinks",
            &format!("{}", stats.symlinks),
            label_style,
            value_style,
        )?;
        if stats.broken_symlinks > 0 {
            self.render_stat(
                w,
                "Broken symlinks",
                &format!("{} ⚠️", stats.broken_symlinks),
                label_style,
                warning_style,
            )?;
        } else {
            self.render_stat(
                w,
                "Broken symlinks",
                &format!("0 ✓"),
                label_style,
                success_style.unwrap_or_default(),
            )?;
        }

        if !stats.permission_errors.is_empty() {
            writeln!(w)?;
            self.render_section_header(w, "Permission Issues", warning_style)?;
            for (name, error) in &stats.permission_errors {
                writeln!(
                    w,
                    "  {}: {}",
                    warning_style.paint(name),
                    error
                )?;
            }
        }

        if !stats.largest_entries.is_empty() {
            writeln!(w)?;
            self.render_section_header(w, "Largest Files", label_style)?;
            for entry in stats.largest_entries.iter().take(5) {
                writeln!(
                    w,
                    "  {} [{}]",
                    label_style.paint(&entry.name),
                    label_style.paint(format_size(entry.size))
                )?;
            }
        }

        if !stats.newest_entries.is_empty() {
            writeln!(w)?;
            self.render_section_header(w, "Most Recent", label_style)?;
            for entry in stats.newest_entries.iter().take(5) {
                let time_str = entry.modified.map_or("N/A".to_string(), |t| {
                    t.format("%Y-%m-%d %H:%M:%S").to_string()
                });
                writeln!(
                    w,
                    "  {} [{}]",
                    label_style.paint(&entry.name),
                    label_style.paint(time_str)
                )?;
            }
        }

        if !stats.extensions.is_empty() {
            writeln!(w)?;
            self.render_section_header(w, "Top Extensions", label_style)?;

            let mut exts: Vec<_> = stats.extensions.iter().collect();
            exts.sort_by(|a, b| b.1 .0.cmp(&a.1 .0));

            for (ext, (count, size)) in exts.iter().take(self.opts.top_extensions) {
                writeln!(
                    w,
                    "  .{}: {} files ({})",
                    label_style.paint(ext),
                    value_style.paint(format!("{}", count)),
                    value_style.paint(format_size(*size))
                ))?;
            }
        }

        writeln!(w)
    }

    fn render_section_header<W: Write>(
        &self,
        w: &mut W,
        title: &str,
        style: Style,
    ) -> io::Result<()> {
        writeln!(w, "{}", style.bold().paint(format!("━━━ {} ━━━", title)))
    }

    fn render_stat<W: Write>(
        &self,
        w: &mut W,
        label: &str,
        value: &str,
        label_style: Style,
        value_style: Style,
    ) -> io::Result<()> {
        writeln!(
            w,
            "  {:<18} {}",
            label_style.paint(format!("{}:", label)),
            value_style.paint(value)
        ))
    }
}

fn format_size(size: u64) -> String {
    const KIB: u64 = 1024;
    const MIB: u64 = KIB * 1024;
    const GIB: u64 = MIB * 1024;
    const TIB: u64 = GIB * 1024;

    if size >= TIB {
        format!("{:.1} TiB", size as f64 / TIB as f64)
    } else if size >= GIB {
        format!("{:.1} GiB", size as f64 / GIB as f64)
    } else if size >= MIB {
        format!("{:.1} MiB", size as f64 / MIB as f64)
    } else if size >= KIB {
        format!("{:.1} KiB", size as f64 / KIB as f64)
    } else {
        format!("{} B", size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDateTime;

    #[derive(Debug, Clone)]
    struct MockEntry {
        pub name: String,
        pub ext: Option<String>,
        pub is_dir: bool,
        pub is_file: bool,
        pub is_link: bool,
        pub is_broken: bool,
        pub has_error: bool,
        pub error_msg: Option<String>,
        pub length: u64,
        pub modified: Option<NaiveDateTime>,
    }

    impl MockEntry {
        fn file(name: &str, ext: Option<&str>, size: u64, mtime: Option<NaiveDateTime>) -> Self {
            Self {
                name: name.to_string(),
                ext: ext.map(|s| s.to_string()),
                is_dir: false,
                is_file: true,
                is_link: false,
                is_broken: false,
                has_error: false,
                error_msg: None,
                length: size,
                modified: mtime,
            }
        }

        fn dir(name: &str) -> Self {
            Self {
                name: name.to_string(),
                ext: None,
                is_dir: true,
                is_file: false,
                is_link: false,
                is_broken: false,
                has_error: false,
                error_msg: None,
                length: 0,
                modified: None,
            }
        }

        fn symlink(name: &str, broken: bool) -> Self {
            Self {
                name: name.to_string(),
                ext: None,
                is_dir: false,
                is_file: false,
                is_link: true,
                is_broken: broken,
                has_error: false,
                error_msg: None,
                length: 0,
                modified: None,
            }
        }

        fn with_error(name: &str, error_msg: &str) -> Self {
            Self {
                name: name.to_string(),
                ext: None,
                is_dir: false,
                is_file: true,
                is_link: false,
                is_broken: false,
                has_error: true,
                error_msg: Some(error_msg.to_string()),
                length: 0,
                modified: None,
            }
        }
    }

    impl SummaryEntry for MockEntry {
        fn name(&self) -> &str {
            &self.name
        }

        fn ext(&self) -> Option<&str> {
            self.ext.as_deref()
        }

        fn is_directory(&self) -> bool {
            self.is_dir
        }

        fn is_file(&self) -> bool {
            self.is_file
        }

        fn is_link(&self) -> bool {
            self.is_link
        }

        fn is_broken_link(&self) -> bool {
            self.is_broken
        }

        fn has_metadata_error(&self) -> bool {
            self.has_error
        }

        fn metadata_error_msg(&self) -> Option<String> {
            self.error_msg.clone()
        }

        fn length(&self) -> u64 {
            self.length
        }

        fn modified_time(&self) -> Option<NaiveDateTime> {
            self.modified
        }
    }

    fn datetime(year: i32, month: u32, day: u32, hour: u32, min: u32, sec: u32) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(
            &format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", year, month, day, hour, min, sec),
            "%Y-%m-%d %H:%M:%S",
        )
        .unwrap()
    }

    #[test]
    fn test_collect_empty() {
        let entries: Vec<MockEntry> = vec![];
        let stats = collect_summary_stats(&entries, 10);

        assert_eq!(stats.total_files, 0);
        assert_eq!(stats.total_dirs, 0);
        assert_eq!(stats.symlinks, 0);
        assert_eq!(stats.broken_symlinks, 0);
        assert_eq!(stats.total_size, 0);
        assert!(stats.extensions.is_empty());
        assert!(stats.largest_entries.is_empty());
        assert!(stats.newest_entries.is_empty());
    }

    #[test]
    fn test_collect_basic_counts() {
        let entries = vec![
            MockEntry::file("a.txt", Some("txt"), 100, None),
            MockEntry::file("b.rs", Some("rs"), 200, None),
            MockEntry::dir("docs"),
            MockEntry::dir("src"),
            MockEntry::dir(".config"),
        ];

        let stats = collect_summary_stats(&entries, 10);

        assert_eq!(stats.total_files, 2);
        assert_eq!(stats.total_dirs, 3);
        assert_eq!(stats.hidden_files, 0);
        assert_eq!(stats.hidden_dirs, 1);
        assert_eq!(stats.total_size, 300);
    }

    #[test]
    fn test_collect_hidden_items() {
        let entries = vec![
            MockEntry::file(".gitignore", None, 10, None),
            MockEntry::file(".bashrc", None, 20, None),
            MockEntry::file("visible.txt", Some("txt"), 100, None),
            MockEntry::dir(".cache"),
            MockEntry::dir("normal_dir"),
        ];

        let stats = collect_summary_stats(&entries, 10);

        assert_eq!(stats.hidden_files, 2);
        assert_eq!(stats.hidden_dirs, 1);
        assert_eq!(stats.total_files - stats.hidden_files, 1);
        assert_eq!(stats.total_dirs - stats.hidden_dirs, 1);
    }

    #[test]
    fn test_collect_symlinks() {
        let entries = vec![
            MockEntry::symlink("good_link", false),
            MockEntry::symlink("bad_link", true),
            MockEntry::symlink("another_good", false),
            MockEntry::file("normal.txt", Some("txt"), 100, None),
        ];

        let stats = collect_summary_stats(&entries, 10);

        assert_eq!(stats.symlinks, 3);
        assert_eq!(stats.broken_symlinks, 1);
    }

    #[test]
    fn test_collect_extensions() {
        let entries = vec![
            MockEntry::file("a.rs", Some("rs"), 100, None),
            MockEntry::file("b.rs", Some("rs"), 200, None),
            MockEntry::file("c.rs", Some("rs"), 300, None),
            MockEntry::file("d.txt", Some("txt"), 50, None),
            MockEntry::file("e.txt", Some("txt"), 60, None),
            MockEntry::file("f.md", Some("md"), 1000, None),
            MockEntry::file("noext", None, 500, None),
        ];

        let stats = collect_summary_stats(&entries, 10);

        assert_eq!(stats.extensions.len(), 3);
        assert_eq!(stats.extensions.get("rs"), Some(&(3, 600)));
        assert_eq!(stats.extensions.get("txt"), Some(&(2, 110)));
        assert_eq!(stats.extensions.get("md"), Some(&(1, 1000)));
    }

    #[test]
    fn test_collect_largest_files() {
        let entries = vec![
            MockEntry::file("small.txt", Some("txt"), 100, None),
            MockEntry::file("large.bin", Some("bin"), 5000, None),
            MockEntry::file("medium.dat", Some("dat"), 1000, None),
            MockEntry::file("huge.iso", Some("iso"), 10000, None),
        ];

        let stats = collect_summary_stats(&entries, 10);

        assert_eq!(stats.largest_entries.len(), 4);
        assert_eq!(stats.largest_entries[0].name, "huge.iso");
        assert_eq!(stats.largest_entries[0].size, 10000);
        assert_eq!(stats.largest_entries[1].name, "large.bin");
        assert_eq!(stats.largest_entries[1].size, 5000);
    }

    #[test]
    fn test_collect_modified_times() {
        let t1 = datetime(2023, 1, 1, 10, 0, 0);
        let t2 = datetime(2023, 1, 2, 12, 0, 0);
        let t3 = datetime(2023, 1, 3, 14, 0, 0);

        let entries = vec![
            MockEntry::file("oldest.txt", Some("txt"), 100, Some(t1)),
            MockEntry::file("newest.txt", Some("txt"), 200, Some(t3)),
            MockEntry::file("middle.txt", Some("txt"), 150, Some(t2)),
        ];

        let stats = collect_summary_stats(&entries, 10);

        assert_eq!(stats.newest_entries.len(), 3);
        assert_eq!(stats.newest_entries[0].name, "newest.txt");
        assert_eq!(stats.newest_entries[0].modified, Some(t3));

        assert_eq!(stats.oldest_entries.len(), 3);
        assert_eq!(stats.oldest_entries[0].name, "oldest.txt");
        assert_eq!(stats.oldest_entries[0].modified, Some(t1));
    }

    #[test]
    fn test_collect_permission_errors() {
        let entries = vec![
            MockEntry::with_error("secret.txt", "Permission denied (os error 13)"),
            MockEntry::file("normal.txt", Some("txt"), 100, None),
            MockEntry::with_error("forbidden.dat", "Operation not permitted"),
        ];

        let stats = collect_summary_stats(&entries, 10);

        assert_eq!(stats.permission_errors.len(), 2);
        assert!(stats.permission_errors.iter().any(|(n, _)| n == "secret.txt"));
        assert!(stats.permission_errors.iter().any(|(n, _)| n == "forbidden.dat"));
    }

    #[test]
    fn test_format_size() {
        assert_eq!(format_size(0), "0 B");
        assert_eq!(format_size(1023), "1023 B");
        assert_eq!(format_size(1024), "1.0 KiB");
        assert_eq!(format_size(2048), "2.0 KiB");
        assert_eq!(format_size(1024 * 1024), "1.0 MiB");
        assert_eq!(format_size(1024 * 1024 * 1024), "1.0 GiB");
        assert_eq!(format_size(1024 * 1024 * 1024 * 1024), "1.0 TiB");
    }
}
