#![cfg(windows)]

pub mod error;
pub mod fetch;
pub mod host;
pub mod legacy;
pub mod locked;
pub mod options;
pub mod panel;
pub mod process;
pub mod registry;
pub mod remote;
pub mod runner;
pub mod shortcuts;
pub mod system;

pub use error::{Result, SetupError};
pub use host::{Holder, Host, ShellPackage, Shortcuts};
pub use options::Options;
pub use registry::UserRegistry;
pub use runner::{Installed, install, uninstall};
