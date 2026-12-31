pub mod bundle;
pub mod files;
#[cfg(windows)]
pub mod gate;
pub mod handover;
pub mod hashing;
pub mod install;
#[cfg(windows)]
pub mod launch;
pub mod leftovers;
pub mod lock;
#[cfg(target_os = "macos")]
pub mod mac;
#[cfg(windows)]
mod mutex;
pub mod paths;
#[cfg(windows)]
pub mod run;
pub mod source;
pub mod stage;
pub mod store;
pub mod swap;
pub mod throttle;

#[cfg(windows)]
pub use gate::FolderGate;
pub use hashing::{HashCache, changed_files, hash_bytes, hash_file, local_path};
pub use install::{Install, InstallError, Installed};
pub use lock::UpdateLock;
pub use paths::Folders;
pub use source::Source;
pub use stage::{Outcome, Progress, Request, StageError, Staged, stage};
pub use swap::{Recovery, recover};
pub use throttle::Throttle;

pub mod applied_notice;
pub mod manual_check;
pub mod support;
