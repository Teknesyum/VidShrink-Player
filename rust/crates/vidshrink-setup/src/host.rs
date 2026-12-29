use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use vidshrink_core::setup::Registry;
use vidshrink_core::update::architecture::ArchitectureDecision;

use crate::Result;

pub trait Holder {
    fn name(&self) -> &str;
    fn id(&self) -> u32;
    fn kill(&self) -> io::Result<()>;
    fn wait(&self, wait: Duration) -> bool;
}

pub trait Shortcuts {
    fn write(&self, link: &Path, target: &Path, folder: &Path, icon: &Path) -> Result<()>;
    fn target(&self, link: &Path) -> Option<String>;
}

pub trait ShellPackage {
    fn registered(&self) -> bool;
    fn remove(&self) -> Result<()>;
    fn register(&self, manifest: &Path, location: &Path) -> bool;
}

pub type Log = dyn Fn(&str) + Send + Sync;
pub type Step = dyn Fn(u8, u8, &str);
pub type FindHolders = dyn Fn(&str) -> Vec<Box<dyn Holder>>;
pub type FindTool = dyn Fn(&str) -> Option<PathBuf>;

pub struct Host {
    pub log: Box<Log>,
    pub step: Box<Step>,
    pub registry: Box<dyn Registry>,
    pub holders: Box<FindHolders>,
    pub delay: Box<dyn Fn(Duration)>,
    pub find_tool: Box<FindTool>,
    pub shortcuts: Option<Box<dyn Shortcuts>>,
    pub package: Option<Box<dyn ShellPackage>>,
    pub windows11: bool,
    pub ui_language: String,
    pub architecture: ArchitectureDecision,
    pub launch: Box<dyn Fn(&Path)>,
    pub association_changed: Box<dyn Fn()>,
    pub environment_changed: Box<dyn Fn()>,
    pub setup_executable: Option<PathBuf>,
    pub process: String,
    pub desktop: PathBuf,
    pub programs: PathBuf,
    pub holder_wait: Duration,
}
