// Prior modification notice in COPYING-NOTICES.txt. SPDX-License-Identifier: GPL-3.0-or-later
//! Shared plumbing for every vi crate and tool.
//!
//! * [`config`]: where the user's files live (never inside the repository).
//! * [`policy`]: the runtime half of rule #1, refusing to write
//!   game-derived data into the source tree.
//! * [`logging`]: one tracing setup for all binaries.

pub mod config;
pub mod compatibility;
pub mod logging;
pub mod pad;
pub mod policy;

pub use config::Config;
pub use policy::{PolicyError, ensure_outside_repo};
