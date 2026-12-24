// SPDX-License-Identifier: GPL-3.0-or-later
// quickloop - minimal-RAM file previewer for Windows. Copyright (C) 2026 quickloop contributors. See LICENSE.

//! Platform-free core of quickloop: the command line, the document layer and the Helper's decisions.
//! The Windows window and Helper live in the binary (`src/win`) and only paint what
//! [`documents::Document::view`] returns.

pub mod bench;
pub mod cli;
pub mod copy_out;
pub mod debug;
pub mod documents;
pub mod file_dialog;
pub mod file_managers;
pub mod handover;
pub mod helper;
pub mod host_frame;
pub mod hotkey;
pub mod i18n;
pub mod launch;
pub mod media_pipe;
pub mod open_file;
pub mod photo_pipe;
pub mod placement;
pub mod preview;
pub mod quicklook_pipe;
pub mod settings;
pub mod shown;
pub mod test_copy;
pub mod update;
pub mod update_cleanup;
pub mod wheel;
