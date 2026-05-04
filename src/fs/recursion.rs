// SPDX-FileCopyrightText: 2024 Christina Sørensen
// SPDX-License-Identifier: EUPL-1.2
//
// SPDX-FileCopyrightText: 2023-2024 Christina Sørensen, eza contributors
// SPDX-FileCopyrightText: 2014 Benjamin Sago
// SPDX-License-Identifier: MIT
//! Recursion and tree traversal strategies.
//!
//! This module encapsulates the logic for recursive directory traversal,
//! including both tree-style (inline) and regular (separate blocks) recursion.
//! It also handles symlink following and depth limits.

use std::path::Component;

use crate::fs::dir_action::RecurseOptions;
use crate::fs::{Dir, File};

/// The type of recursion to perform.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecursionType {
    /// Don't recurse at all.
    None,

    /// Recurse and display subdirectories as separate blocks.
    ///
    /// This is used for `--recurse` without `--tree`.
    Blocks,

    /// Recurse and display as a tree structure.
    ///
    /// This is used for `--tree`.
    Tree,
}

/// Strategy for recursive directory traversal.
///
/// This struct encapsulates all the decisions about when and how to recurse
/// into directories, including depth limits and symlink following.
#[derive(Debug, Clone)]
pub struct RecursionStrategy {
    /// The type of recursion to perform.
    recursion_type: RecursionType,

    /// Maximum recursion depth, if limited.
    max_depth: Option<usize>,

    /// Whether to follow symbolic links to directories.
    follow_links: bool,
}

impl RecursionStrategy {
    /// Create a non-recursive strategy.
    #[must_use]
    pub fn none() -> Self {
        Self {
            recursion_type: RecursionType::None,
            max_depth: None,
            follow_links: false,
        }
    }

    /// Create a strategy from recursion options.
    #[must_use]
    pub fn from_options(opts: Option<&RecurseOptions>, follow_links: bool) -> Self {
        match opts {
            Some(o) if o.tree => Self {
                recursion_type: RecursionType::Tree,
                max_depth: o.max_depth,
                follow_links,
            },
            Some(o) => Self {
                recursion_type: RecursionType::Blocks,
                max_depth: o.max_depth,
                follow_links,
            },
            None => Self {
                recursion_type: RecursionType::None,
                max_depth: None,
                follow_links,
            },
        }
    }

    /// Get the type of recursion.
    #[must_use]
    pub fn recursion_type(&self) -> RecursionType {
        self.recursion_type
    }

    /// Check if we're recursing at all.
    #[must_use]
    pub fn is_recursing(&self) -> bool {
        self.recursion_type != RecursionType::None
    }

    /// Check if we're using tree-style recursion.
    #[must_use]
    pub fn is_tree(&self) -> bool {
        self.recursion_type == RecursionType::Tree
    }

    /// Check if we're using block-style recursion.
    #[must_use]
    pub fn is_blocks(&self) -> bool {
        self.recursion_type == RecursionType::Blocks
    }

    /// Check if we should follow symbolic links to directories.
    #[must_use]
    pub fn follow_links(&self) -> bool {
        self.follow_links
    }

    /// Calculate the depth of a directory path.
    ///
    /// This counts the path components, excluding `.` which is commonly
    /// used as the starting point.
    #[must_use]
    pub fn calculate_depth(dir: &Dir) -> usize {
        dir.path
            .components()
            .filter(|&c| c != Component::CurDir)
            .count()
            + 1
    }

    /// Check if a directory at the given depth is too deep to recurse into.
    #[must_use]
    pub fn is_too_deep(&self, depth: usize) -> bool {
        self.max_depth.is_some_and(|max| max <= depth)
    }

    /// Check if a file should be recursed into.
    ///
    /// This considers:
    /// - Whether the file is a directory (or symlink to directory, depending on follow_links)
    /// - Whether we've exceeded the recursion depth limit
    /// - Whether the file is `.` or `..` (these are never recursed into)
    ///
    /// # Returns
    /// `true` if the file should be recursed into, `false` otherwise.
    #[must_use]
    pub fn should_recurse_into(&self, file: &File<'_>, current_depth: usize) -> bool {
        if !self.is_recursing() {
            return false;
        }

        if self.is_too_deep(current_depth) {
            return false;
        }

        if file.is_all_all {
            return false;
        }

        if self.follow_links {
            file.points_to_directory()
        } else {
            file.is_directory()
        }
    }

    /// Check if a file is a directory (accounting for symlink following).
    ///
    /// This is a helper that combines `follow_links` with the appropriate
    /// method on `File`.
    #[must_use]
    pub fn is_directory(&self, file: &File<'_>) -> bool {
        if self.follow_links {
            file.points_to_directory()
        } else {
            file.is_directory()
        }
    }

    /// Extract child directories from a list of files.
    ///
    /// This filters out non-directories and `.`/`..` entries.
    /// It's used for block-style recursion.
    #[must_use]
    pub fn extract_child_dirs(&self, files: &[File<'_>]) -> Vec<Dir> {
        files
            .iter()
            .filter(|f| {
                (if self.follow_links {
                    f.points_to_directory()
                } else {
                    f.is_directory()
                }) && !f.is_all_all
            })
            .map(File::to_dir)
            .collect()
    }

    /// Get the raw recurse options if we're recursing.
    ///
    /// This is used internally by the details renderer which still expects
    /// the old `Option<RecurseOptions>` type.
    #[must_use]
    pub fn as_raw_options(&self) -> Option<RecurseOptions> {
        match self.recursion_type {
            RecursionType::None => None,
            RecursionType::Blocks => Some(RecurseOptions {
                tree: false,
                max_depth: self.max_depth,
            }),
            RecursionType::Tree => Some(RecurseOptions {
                tree: true,
                max_depth: self.max_depth,
            }),
        }
    }
}

impl Default for RecursionStrategy {
    fn default() -> Self {
        Self::none()
    }
}

/// Helper to check for potential conflicts between options.
///
/// This module provides functions to validate option combinations that
/// don't make sense together, such as:
/// - `--tree` with `-aa` (which shows `.` and `..` but they won't be recursed into)
///
/// Note: These are not necessarily errors, but may be worth warning about.
pub mod conflicts {
    use crate::fs::{DotFilter, dir_action::RecurseOptions};

    /// Check if `--tree` and `-aa` (show `.` and `..`) are both enabled.
    ///
    /// While this combination technically works (`.` and `..` are displayed
    /// but not recursed into), it can be confusing to users.
    ///
    /// # Returns
    /// `true` if there's a potential conflict, `false` otherwise.
    #[must_use]
    pub fn tree_with_all_all(
        recurse_opts: Option<&RecurseOptions>,
        dot_filter: DotFilter,
    ) -> bool {
        recurse_opts.is_some_and(|o| o.tree) && dot_filter == DotFilter::DotfilesAndDots
    }
}
