// SPDX-FileCopyrightText: 2024 Christina Sørensen
// SPDX-License-Identifier: EUPL-1.2
//
// SPDX-FileCopyrightText: 2023-2024 Christina Sørensen, eza contributors
// SPDX-FileCopyrightText: 2014 Benjamin Sago
// SPDX-License-Identifier: MIT
//! Mode dispatcher for output rendering.
//!
//! This module encapsulates the logic for selecting and invoking the correct
//! renderer based on the output mode (Grid, Details, GridDetails, Lines).
//! It reduces the coupling between main.rs and the individual output modules.

use std::io::{self, Write};

use crate::fs::filter::FileFilter;
use crate::fs::recursion::RecursionStrategy;
use crate::fs::{Dir, File};
use crate::output::context::OutputContext;
use crate::output::file_name::Options as FileStyle;
use crate::output::{Mode, details, grid, grid_details, lines};

/// The render request contains all information needed to render a list of files.
///
/// This struct consolidates parameters that were previously passed as separate
/// arguments to the `print_files` function in main.rs.
pub struct RenderRequest<'a, 'dir> {
    /// The directory being rendered, if any.
    ///
    /// This is `None` when rendering files passed directly on the command line
    /// that aren't part of a directory listing.
    pub dir: Option<&'dir Dir>,

    /// The files to render.
    pub files: Vec<File<'dir>>,

    /// The output mode to use.
    pub mode: &'a Mode,

    /// The file style options.
    pub file_style: &'a FileStyle,

    /// The file filter (for sorting, etc.).
    pub filter: &'a FileFilter,

    /// The recursion strategy.
    pub recursion: &'a RecursionStrategy,
}

/// Dispatches render requests to the appropriate renderer.
///
/// This struct encapsulates the mode-matching logic that was previously
/// in main.rs's `print_files` method.
pub struct ModeDispatcher;

impl ModeDispatcher {
    /// Dispatch a render request to the appropriate renderer.
    ///
    /// This method examines the mode and output context to select the
    /// correct renderer, then invokes it with the appropriate parameters.
    ///
    /// # Behavior
    /// - `Mode::Grid`: Uses grid view if console width is available;
    ///   falls back to lines view otherwise (non-TTY).
    /// - `Mode::Details`: Uses details/table view.
    /// - `Mode::GridDetails`: Uses grid-details view if console width is
    ///   available and there are enough rows; falls back to details view.
    /// - `Mode::Lines`: Uses simple one-file-per-line view.
    pub fn dispatch<'a, 'dir, W: Write>(
        request: RenderRequest<'a, 'dir>,
        context: &'a OutputContext<'a>,
        writer: &mut W,
    ) -> io::Result<()> {
        let RenderRequest {
            dir,
            files,
            mode,
            file_style,
            filter,
            recursion,
        } = request;

        let recursing = recursion.is_recursing();
        let only_files = filter.flags.contains(&crate::fs::filter::FileFilterFlags::OnlyFiles);

        let mut files = files;

        if recursing && only_files {
            files = files
                .into_iter()
                .filter(|f| !f.is_directory())
                .collect::<Vec<_>>();
        }

        if files.is_empty() {
            return Ok(());
        }

        match (mode, context.console_width) {
            (Mode::Grid(opts), Some(console_width)) => {
                let r = grid::Render {
                    files,
                    theme: context.theme,
                    file_style,
                    opts,
                    console_width,
                    filter,
                };
                r.render(writer)
            }

            (Mode::Grid(opts), None) => {
                let r = grid::Render {
                    files,
                    theme: context.theme,
                    file_style,
                    opts,
                    console_width: 80,
                    filter,
                };
                r.render(writer)
            }

            (Mode::Lines, _) => {
                let r = lines::Render {
                    files,
                    theme: context.theme,
                    file_style,
                    filter,
                };
                r.render(writer)
            }

            (Mode::Details(opts), _) => {
                let r = details::Render {
                    dir,
                    files,
                    theme: context.theme,
                    file_style,
                    opts,
                    recurse: recursion.as_raw_options(),
                    filter,
                    git_ignoring: context.git_ignoring,
                    git: context.git,
                    git_repos: context.git_repos,
                };
                r.render(writer)
            }

            (Mode::GridDetails(opts), Some(console_width)) => {
                let details = &opts.details;
                let row_threshold = opts.row_threshold;

                let r = grid_details::Render {
                    dir,
                    files,
                    theme: context.theme,
                    file_style,
                    details,
                    filter,
                    row_threshold,
                    git_ignoring: context.git_ignoring,
                    git: context.git,
                    console_width,
                    git_repos: context.git_repos,
                };
                r.render(writer)
            }

            (Mode::GridDetails(opts), None) => {
                let opts = &opts.to_details_options();
                let r = details::Render {
                    dir,
                    files,
                    theme: context.theme,
                    file_style,
                    opts,
                    recurse: recursion.as_raw_options(),
                    filter,
                    git_ignoring: context.git_ignoring,
                    git: context.git,
                    git_repos: context.git_repos,
                };
                r.render(writer)
            }
        }
    }
}

/// Helpers for determining mode behavior.
///
/// These functions provide insights into how a mode will behave in
/// different contexts (TTY vs non-TTY, etc.).
pub mod mode_behavior {
    use crate::output::Mode;

    /// Check if a mode will use grid-based output given a TTY context.
    ///
    /// # Returns
    /// - `true` if the mode is `Grid` or `GridDetails` and we have a TTY.
    /// - `false` otherwise (including when `GridDetails` falls back to
    ///   `Details` in non-TTY mode).
    #[must_use]
    pub fn will_use_grid(mode: &Mode, is_tty: bool) -> bool {
        match mode {
            Mode::Grid(_) => is_tty,
            Mode::GridDetails(_) => is_tty,
            Mode::Details(_) | Mode::Lines => false,
        }
    }

    /// Get the effective mode for a given context.
    ///
    /// This accounts for fallback behavior:
    /// - `GridDetails` falls back to `Details` in non-TTY mode
    /// - `Grid` remains `Grid` but uses default width in non-TTY mode
    #[must_use]
    pub fn effective_mode(mode: &Mode, is_tty: bool) -> EffectiveMode {
        match (mode, is_tty) {
            (Mode::Grid(_), true) => EffectiveMode::Grid,
            (Mode::Grid(_), false) => EffectiveMode::GridNonTty,
            (Mode::Lines, _) => EffectiveMode::Lines,
            (Mode::Details(_), _) => EffectiveMode::Details,
            (Mode::GridDetails(_), true) => EffectiveMode::GridDetails,
            (Mode::GridDetails(_), false) => EffectiveMode::Details,
        }
    }

    /// The effective output mode after accounting for context.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum EffectiveMode {
        /// Grid view (TTY mode).
        Grid,
        /// Grid view (non-TTY mode, uses default width).
        GridNonTty,
        /// Simple one-file-per-line view.
        Lines,
        /// Details/table view.
        Details,
        /// Grid-details view.
        GridDetails,
    }

    impl EffectiveMode {
        /// Check if this is a details-style mode.
        #[must_use]
        pub fn is_details_style(self) -> bool {
            matches!(self, Self::Details | Self::GridDetails)
        }

        /// Check if this is a grid-style mode.
        #[must_use]
        pub fn is_grid_style(self) -> bool {
            matches!(self, Self::Grid | Self::GridNonTty | Self::GridDetails)
        }
    }
}
