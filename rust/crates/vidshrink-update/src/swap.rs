use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use vidshrink_core::json::Json;

use crate::files::read_text;

#[cfg(test)]
mod tests;

pub const JOURNAL_NAME: &str = ".update-inplace.json";
pub const RETIRED_SUFFIX: &str = ".old";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recovery {
    Nothing,
    RolledBack,
    Stuck,
}

#[derive(Debug, thiserror::Error)]
pub enum SwapError {
    #[error("yarım kalan önceki güncelleme geri alınamadı")]
    Stuck,
    #[error("takas düştü, eski sürüm yerinde: {0}")]
    RolledBack(io::Error),
    #[error("takas düştü, geri alma da yarım kaldı: {0}")]
    HalfDone(io::Error),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Replacement {
    pub target: PathBuf,
    pub staged: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Step {
    target: PathBuf,
    retired: PathBuf,
    staged: PathBuf,
    existed: bool,
}

type Tick<'a> = &'a mut dyn FnMut() -> io::Result<()>;

pub(crate) fn swap(app: &Path, stage: &Path, items: &[Replacement]) -> Result<(), SwapError> {
    swap_with(app, stage, items, &mut || Ok(()))
}

pub fn recover(app: &Path) -> Recovery {
    recover_with(app, &mut || Ok(()))
}

pub fn has_pending(app: &Path) -> bool {
    app.join(JOURNAL_NAME).exists()
}

fn swap_with(
    app: &Path,
    stage: &Path,
    items: &[Replacement],
    tick: Tick<'_>,
) -> Result<(), SwapError> {
    if recover(app) == Recovery::Stuck {
        return Err(SwapError::Stuck);
    }
    let steps: Vec<Step> = items.iter().map(plan).collect();
    let journal = app.join(JOURNAL_NAME);
    let result = write_journal(&journal, stage, &steps).and_then(|()| run(&journal, &steps, tick));
    result.map_err(|error| {
        if undo(&steps, &mut || Ok(()))
            .and_then(|()| remove(&journal))
            .is_ok()
        {
            SwapError::RolledBack(error)
        } else {
            SwapError::HalfDone(error)
        }
    })
}

fn run(journal: &Path, steps: &[Step], tick: Tick<'_>) -> io::Result<()> {
    for step in steps {
        if let Some(folder) = step.target.parent() {
            fs::create_dir_all(folder)?;
        }
        if step.existed {
            tick()?;
            fs::rename(&step.target, &step.retired)?;
        }
        tick()?;
        fs::rename(&step.staged, &step.target)?;
    }
    tick()?;
    remove(journal)
}

fn recover_with(app: &Path, tick: Tick<'_>) -> Recovery {
    let journal = app.join(JOURNAL_NAME);
    let text = match read_text(&journal) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Recovery::Nothing,
        Err(e) if e.kind() == io::ErrorKind::InvalidData => String::new(),
        Err(_) => return Recovery::Stuck,
    };
    let steps = Json::parse(&text).ok().and_then(|root| read_steps(&root));
    let (steps, done) = match steps {
        Some(steps) => (steps, Recovery::RolledBack),
        None => (Vec::new(), Recovery::Nothing),
    };
    match undo(&steps, tick).and_then(|()| remove(&journal)) {
        Ok(()) => done,
        Err(_) => Recovery::Stuck,
    }
}

fn undo(steps: &[Step], tick: Tick<'_>) -> io::Result<()> {
    let mut failure = None;
    for step in steps.iter().rev() {
        if let Err(error) = undo_step(step, tick) {
            failure.get_or_insert(error);
        }
    }
    failure.map_or(Ok(()), Err)
}

fn undo_step(step: &Step, tick: Tick<'_>) -> io::Result<()> {
    let taken = if step.existed {
        step.retired.try_exists()?
    } else {
        !step.staged.try_exists()?
    };
    if !taken {
        return Ok(());
    }
    if step.target.try_exists()? {
        tick()?;
        if step.staged.try_exists()? {
            fs::remove_file(&step.target)?;
        } else {
            if let Some(folder) = step.staged.parent() {
                fs::create_dir_all(folder)?;
            }
            fs::rename(&step.target, &step.staged)?;
        }
    }
    if step.existed {
        tick()?;
        fs::rename(&step.retired, &step.target)?;
    }
    Ok(())
}

pub(crate) fn sweep(folder: &Path, recursive: bool) -> usize {
    let Ok(entries) = fs::read_dir(folder) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_dir() {
            if recursive {
                removed += sweep(&path, true);
            }
        } else if entry
            .file_name()
            .to_string_lossy()
            .ends_with(RETIRED_SUFFIX)
            && fs::remove_file(&path).is_ok()
        {
            removed += 1;
        }
    }
    removed
}

fn plan(item: &Replacement) -> Step {
    let existed = item.target.exists();
    Step {
        retired: retired_name(&item.target),
        target: item.target.clone(),
        staged: item.staged.clone(),
        existed,
    }
}

pub(crate) fn retired_name(target: &Path) -> PathBuf {
    let with = |suffix: &str| {
        let mut name = target.as_os_str().to_owned();
        name.push(suffix);
        PathBuf::from(name)
    };
    let plain = with(RETIRED_SUFFIX);
    let _ = fs::remove_file(&plain);
    if !plain.exists() {
        return plain;
    }
    (0..)
        .map(|n| with(&format!(".{n}{RETIRED_SUFFIX}")))
        .find(|path| !path.exists())
        .unwrap_or(plain)
}

fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

fn write_journal(path: &Path, stage: &Path, steps: &[Step]) -> io::Result<()> {
    let text = |p: &Path| {
        p.to_str()
            .map(Json::from)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "yol UTF-8 değil"))
    };
    let steps = steps
        .iter()
        .map(|s| {
            Ok(Json::Obj(vec![
                ("target".to_owned(), text(&s.target)?),
                ("retired".to_owned(), text(&s.retired)?),
                ("staged".to_owned(), text(&s.staged)?),
                ("existed".to_owned(), Json::Bool(s.existed)),
            ]))
        })
        .collect::<io::Result<Vec<_>>>()?;
    let root = Json::Obj(vec![
        ("stage".to_owned(), text(stage)?),
        ("steps".to_owned(), Json::Arr(steps)),
    ]);
    let mut file = File::create(path)?;
    file.write_all(root.to_indented().as_bytes())?;
    file.sync_all()
}

fn read_steps(root: &Json) -> Option<Vec<Step>> {
    root.get("steps")?
        .items()?
        .iter()
        .map(|step| {
            let path = |name| step.get(name)?.as_str().map(PathBuf::from);
            Some(Step {
                target: path("target")?,
                retired: path("retired")?,
                staged: path("staged")?,
                existed: step.get("existed")?.as_bool()?,
            })
        })
        .collect()
}
