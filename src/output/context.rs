// SPDX-FileCopyrightText: 2024 Christina Sørensen
// SPDX-License-Identifier: EUPL-1.2
//
// SPDX-FileCopyrightText: 2023-2024 Christina Sørensen, eza contributors
// SPDX-FileCopyrightText: 2014 Benjamin Sago
// SPDX-License-Identifier: MIT
//! Output context for rendering files.
//!
//! This module provides a unified context for all output rendering operations,
//! consolidating theme, terminal width, Git information, and other parameters
//! that were previously scattered across multiple function parameters.

use crate::fs::feature::git::GitCache;
use crate::theme::Theme;

/// The output context contains all information needed to render files.
///
/// This struct consolidates parameters that were previously passed as separate
/// arguments to various render functions, reducing coupling between main.rs
/// and the output modules.
#[derive(Debug, Clone)]
pub struct OutputContext<'a> {
    /// The theme to use for coloring output.
    pub theme: &'a Theme,

    /// The detected width of the console, if available.
    ///
    /// `None` means we're not connected to a TTY (e.g., output is piped).
    pub console_width: Option<usize>,

    /// Reference to the Git cache, if available.
    pub git: Option<&'a GitCache>,

    /// Whether we are checking and ignoring Git-ignored files.
    pub git_ignoring: bool,

    /// Whether to scan for Git repositories in subdirectories.
    pub git_repos: bool,
}

impl<'a> OutputContext<'a> {
    /// Create a new output context.
    #[must_use]
    pub fn new(theme: &'a Theme) -> Self {
        Self {
            theme,
            console_width: None,
            git: None,
            git_ignoring: false,
            git_repos: false,
        }
    }

    /// Set the console width.
    #[must_use]
    pub fn with_console_width(mut self, width: Option<usize>) -> Self {
        self.console_width = width;
        self
    }

    /// Set the Git cache.
    #[must_use]
    pub fn with_git(mut self, git: Option<&'a GitCache>) -> Self {
        self.git = git;
        self
    }

    /// Set whether to ignore Git-ignored files.
    #[must_use]
    pub fn with_git_ignoring(mut self, git_ignoring: bool) -> Self {
        self.git_ignoring = git_ignoring;
        self
    }

    /// Set whether to scan for Git repositories.
    #[must_use]
    pub fn with_git_repos(mut self, git_repos: bool) -> Self {
        self.git_repos = git_repos;
        self
    }

    /// Get the console width, falling back to a default if not available.
    ///
    /// When output is not a TTY, this returns 80 as a reasonable default.
    #[must_use]
    pub fn console_width_or_default(&self) -> usize {
        self.console_width.unwrap_or(80)
    }

    /// Check if we're connected to a TTY.
    #[must_use]
    pub fn is_tty(&self) -> bool {
        self.console_width.is_some()
    }
}
