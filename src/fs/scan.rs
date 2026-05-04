// SPDX-FileCopyrightText: 2024 Christina Sørensen
// SPDX-License-Identifier: EUPL-1.2
//
// SPDX-FileCopyrightText: 2023-2024 Christina Sørensen, eza contributors
// SPDX-FileCopyrightText: 2014 Benjamin Sago
// SPDX-License-Identifier: MIT
//! Directory scanning result encapsulation.
//!
//! This module provides a clean abstraction over directory scanning results,
//! separating the concerns of reading directory contents from filtering,
//! sorting, and recursive traversal.

use std::path::PathBuf;

use crate::fs::filter::FileFilter;
use crate::fs::feature::git::GitCache;
use crate::fs::{Dir, File, DotFilter};

/// Configuration for scanning a directory.
///
/// This struct encapsulates all the parameters needed to scan a directory,
/// including how to filter files, whether to dereference symlinks, and
/// Git-related options.
#[derive(Debug, Clone)]
pub struct ScanConfig {
    /// How to filter dotfiles (hidden files).
    pub dot_filter: DotFilter,

    /// Whether to check and ignore Git-ignored files.
    pub git_ignoring: bool,

    /// Whether to dereference symbolic links when querying information.
    pub deref_links: bool,

    /// Whether to calculate directory sizes recursively.
    pub total_size: bool,
}

impl ScanConfig {
    /// Create a new scan configuration with default values.
    #[must_use]
    pub fn new() -> Self {
        Self {
            dot_filter: DotFilter::default(),
            git_ignoring: false,
            deref_links: false,
            total_size: false,
        }
    }

    /// Set the dot filter for this configuration.
    #[must_use]
    pub fn with_dot_filter(mut self, dot_filter: DotFilter) -> Self {
        self.dot_filter = dot_filter;
        self
    }

    /// Set whether to ignore Git-ignored files.
    #[must_use]
    pub fn with_git_ignoring(mut self, git_ignoring: bool) -> Self {
        self.git_ignoring = git_ignoring;
        self
    }

    /// Set whether to dereference symbolic links.
    #[must_use]
    pub fn with_deref_links(mut self, deref_links: bool) -> Self {
        self.deref_links = deref_links;
        self
    }

    /// Set whether to calculate total directory sizes.
    #[must_use]
    pub fn with_total_size(mut self, total_size: bool) -> Self {
        self.total_size = total_size;
        self
    }
}

impl Default for ScanConfig {
    fn default() -> Self {
        Self::new()
    }
}

/// The result of scanning a directory.
///
/// This struct owns the files collected from a directory scan and provides
/// methods to filter and sort them. It decouples the directory reading
/// phase from the output phase.
pub struct DirScanResult<'dir, 'ig> {
    /// The directory that was scanned.
    dir: &'dir Dir,

    /// The files collected from the directory.
    files: Vec<File<'dir>>,

    /// Reference to the Git cache, if available.
    git: Option<&'ig GitCache>,

    /// The configuration used for this scan.
    config: ScanConfig,
}

impl<'dir, 'ig> DirScanResult<'dir, 'ig> {
    /// Create a new directory scan result by scanning the given directory.
    ///
    /// This reads all files from the directory using the provided configuration.
    pub fn scan(
        dir: &'dir Dir,
        config: ScanConfig,
        git: Option<&'ig GitCache>,
    ) -> Self {
        let files: Vec<File<'dir>> = dir
            .files(
                config.dot_filter,
                git,
                config.git_ignoring,
                config.deref_links,
                config.total_size,
            )
            .collect();

        Self {
            dir,
            files,
            git,
            config,
        }
    }

    /// Create a scan result from an existing list of files.
    ///
    /// This is useful when you already have files and want to wrap them
    /// in a scan result for consistency.
    #[must_use]
    pub fn from_files(
        dir: &'dir Dir,
        files: Vec<File<'dir>>,
        config: ScanConfig,
        git: Option<&'ig GitCache>,
    ) -> Self {
        Self {
            dir,
            files,
            git,
            config,
        }
    }

    /// Get a reference to the directory that was scanned.
    #[must_use]
    pub fn dir(&self) -> &'dir Dir {
        self.dir
    }

    /// Get a reference to the files in this scan result.
    #[must_use]
    pub fn files(&self) -> &[File<'dir>] {
        &self.files
    }

    /// Get a mutable reference to the files in this scan result.
    #[must_use]
    pub fn files_mut(&mut self) -> &mut Vec<File<'dir>> {
        &mut self.files
    }

    /// Consume this scan result and return the files.
    #[must_use]
    pub fn into_files(self) -> Vec<File<'dir>> {
        self.files
    }

    /// Get the path of the scanned directory.
    #[must_use]
    pub fn path(&self) -> &PathBuf {
        &self.dir.path
    }

    /// Get the scan configuration used for this result.
    #[must_use]
    pub fn config(&self) -> &ScanConfig {
        &self.config
    }

    /// Get the Git cache, if available.
    #[must_use]
    pub fn git(&self) -> Option<&'ig GitCache> {
        self.git
    }

    /// Filter child files using the given filter.
    ///
    /// This applies ignore patterns and file type filters appropriate for
    /// files found inside a directory (as opposed to command-line arguments).
    pub fn filter_child_files(&mut self, filter: &FileFilter, is_recurse: bool) {
        filter.filter_child_files(is_recurse, &mut self.files);
    }

    /// Filter argument files using the given filter.
    ///
    /// This applies ignore patterns to files specified on the command line.
    pub fn filter_argument_files(&mut self, filter: &FileFilter) {
        filter.filter_argument_files(&mut self.files);
    }

    /// Sort the files using the given filter's sort configuration.
    pub fn sort_files(&mut self, filter: &FileFilter) {
        filter.sort_files(&mut self.files);
    }

    /// Check if this scan result contains any files.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// Get the number of files in this scan result.
    #[must_use]
    pub fn len(&self) -> usize {
        self.files.len()
    }

    /// Extract subdirectories from the files for recursive traversal.
    ///
    /// This is used when recursing into directories (non-tree mode).
    /// It filters out the `.` and `..` entries and returns directories
    /// that should be recursed into.
    ///
    /// # Arguments
    /// * `follow_links` - Whether to follow symlinks to directories.
    /// * `is_recursing` - Whether we're in a recursive context (determines
    ///   if `.` and `..` should be skipped).
    #[must_use]
    pub fn extract_child_dirs(&self, follow_links: bool) -> Vec<Dir> {
        self.files
            .iter()
            .filter(|f| {
                (if follow_links {
                    f.points_to_directory()
                } else {
                    f.is_directory()
                }) && !f.is_all_all
            })
            .map(File::to_dir)
            .collect()
    }
}

/// Builder for creating directory scan results.
///
/// This provides a fluent API for configuring and executing directory scans.
pub struct DirScanner<'ig> {
    config: ScanConfig,
    git: Option<&'ig GitCache>,
}

impl<'ig> DirScanner<'ig> {
    /// Create a new directory scanner.
    #[must_use]
    pub fn new() -> Self {
        Self {
            config: ScanConfig::new(),
            git: None,
        }
    }

    /// Set the dot filter.
    #[must_use]
    pub fn dot_filter(mut self, dot_filter: DotFilter) -> Self {
        self.config.dot_filter = dot_filter;
        self
    }

    /// Set whether to ignore Git-ignored files.
    #[must_use]
    pub fn git_ignoring(mut self, git_ignoring: bool) -> Self {
        self.config.git_ignoring = git_ignoring;
        self
    }

    /// Set the Git cache.
    #[must_use]
    pub fn git(mut self, git: Option<&'ig GitCache>) -> Self {
        self.git = git;
        self
    }

    /// Set whether to dereference symlinks.
    #[must_use]
    pub fn deref_links(mut self, deref_links: bool) -> Self {
        self.config.deref_links = deref_links;
        self
    }

    /// Set whether to calculate total directory sizes.
    #[must_use]
    pub fn total_size(mut self, total_size: bool) -> Self {
        self.config.total_size = total_size;
        self
    }

    /// Scan a directory using the configured options.
    pub fn scan<'dir>(self, dir: &'dir Dir) -> DirScanResult<'dir, 'ig> {
        DirScanResult::scan(dir, self.config, self.git)
    }
}

impl<'ig> Default for DirScanner<'ig> {
    fn default() -> Self {
        Self::new()
    }
}
