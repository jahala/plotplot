//! plotplot, the stem of the garden.
//!
//! The library holds the pure parts: the error type every face returns, the three harnesses
//! and their payloads, the bed the rest of the crate consumes, the two contracts
//! (`garden.json` and `garden.lock`) and their schemas, the layout of a planted repository,
//! the renderers for what `init` writes into one, the nine questions `doctor` asks of a
//! planted repository, and the SARIF 2.1.0 every gate speaks. Every path is a function of a
//! repository root that the caller supplies; nothing here reads the current directory, and
//! nothing here panics on input.
//!
//! What touches the world has one home each: `files`, `git`, `process`, `fetch` and `clock`.
//! A module with a folder beside it is one face: the file holds what the command does, and the
//! folder holds the parts it is made of.

pub mod bed;
pub mod bundle;
pub mod check;
pub mod checkout;
pub mod cli;
pub mod clock;
pub mod deny;
pub mod doctor;
pub mod error;
pub mod fetch;
pub mod files;
pub mod friction;
pub mod git;
pub mod harness;
pub mod hook;
pub mod init;
pub mod install;
pub mod layout;
pub mod lock;
pub mod manifest;
pub mod plant;
pub mod platform;
pub mod process;
pub mod receipt;
pub mod redact;
pub mod sarif;
pub mod shell;
pub mod status;
pub mod table;
pub mod tool;

/// The stem's own version, the first line of `plotplot version`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
