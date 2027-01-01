use std::path::Path;

use thiserror::Error;
use vidshrink_core::edit::export::{EditExportSettings, ExportPlan};
use vidshrink_core::edit::project::{EditProjectJob, ProjectJobError};
use vidshrink_core::edit::still;
use vidshrink_core::naming;

use crate::command::OnProgress;
use crate::edit_assets::source_stamp;
use crate::edit_export::{EditExport, EditExportError};
use crate::edit_projects::{read, same_path};
use crate::runner::Runner;
use crate::tools::Cancel;

#[derive(Debug, Error)]
pub enum EditDeliveryError {
    #[error("not a readable editor project: {0}")]
    Unreadable(String),
    #[error("the project has no clip to deliver: {0}")]
    Empty(String),
    #[error("a source has changed or is missing: {0}")]
    Stale(String),
    #[error("the output would overwrite a source or the project: {0}")]
    SameOutput(String),
    #[error("reversed clip {clips} is longer than the memory limit ({limit_seconds} s)")]
    ReverseLimit { clips: String, limit_seconds: f64 },
    #[error(transparent)]
    Export(#[from] EditExportError),
}

impl EditDeliveryError {
    pub fn is_canceled(&self) -> bool {
        matches!(self, Self::Export(error) if error.is_canceled())
    }
}

pub fn open_project(project: &str) -> Result<EditProjectJob, EditDeliveryError> {
    let unreadable = || EditDeliveryError::Unreadable(project.to_owned());
    read(Path::new(project))
        .ok_or_else(unreadable)?
        .to_job(source_stamp)
        .map_err(|error| match error {
            ProjectJobError::Stale(path) => EditDeliveryError::Stale(path),
            ProjectJobError::Edit(_) => EditDeliveryError::Empty(project.to_owned()),
        })
}

pub fn is_generated_still(source: &Path) -> bool {
    source
        .parent()
        .and_then(Path::file_name)
        .is_some_and(|name| name == still::FOLDER_NAME)
}

pub fn default_output(job: &EditProjectJob, project: &str) -> String {
    let source = Path::new(job.sources.first().map_or("", String::as_str));
    let base = match (Path::new(project).parent(), source.file_name()) {
        (Some(folder), Some(name)) if is_generated_still(source) => folder.join(name),
        _ => source.to_path_buf(),
    };
    naming::edited(&base.to_string_lossy(), |path| Path::new(path).exists())
}

pub fn check_output(
    job: &EditProjectJob,
    project: &str,
    output: &str,
) -> Result<(), EditDeliveryError> {
    if same_path(project, output) || job.sources.iter().any(|s| same_path(s, output)) {
        Err(EditDeliveryError::SameOutput(output.to_owned()))
    } else {
        Ok(())
    }
}

pub fn check_reverse(plan: &ExportPlan) -> Result<(), EditDeliveryError> {
    if plan.reverse_over_limit.is_empty() {
        return Ok(());
    }
    let clips: Vec<_> = plan
        .reverse_over_limit
        .iter()
        .map(|i| (i + 1).to_string())
        .collect();
    Err(EditDeliveryError::ReverseLimit {
        clips: clips.join(", "),
        limit_seconds: plan.reverse_limit_seconds,
    })
}

impl Runner<'_> {
    pub fn deliver_project(
        &self,
        project: &str,
        progress: Option<OnProgress>,
    ) -> Result<String, EditDeliveryError> {
        let job = open_project(project)?;
        let output = default_output(&job, project);
        check_output(&job, project, &output)?;
        let settings = EditExportSettings::default();
        let plan = self.prepare_edit(&EditExport::of(&job, &settings), Path::new(&output))?;
        check_reverse(&plan)?;
        self.export_edit(&plan, progress)?;
        Ok(plan.output_path)
    }
}

#[derive(Debug, Default)]
pub enum EditBatchState {
    #[default]
    Waiting,
    Running,
    Done(String),
    Failed(EditDeliveryError),
    Canceled,
}

#[derive(Debug)]
pub struct EditBatchItem {
    path: String,
    state: EditBatchState,
}

impl EditBatchItem {
    pub fn path(&self) -> &str {
        &self.path
    }

    pub fn state(&self) -> &EditBatchState {
        &self.state
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EditBatchSummary {
    pub done: usize,
    pub failed: usize,
    pub canceled: usize,
}

#[derive(Debug, Default)]
pub struct EditBatch {
    items: Vec<EditBatchItem>,
}

impl EditBatch {
    pub fn items(&self) -> &[EditBatchItem] {
        &self.items
    }

    pub fn add(&mut self, paths: impl IntoIterator<Item = String>) -> &[EditBatchItem] {
        let before = self.items.len();
        for path in paths {
            if !self.items.iter().any(|i| same_path(&i.path, &path)) {
                self.items.push(EditBatchItem {
                    path,
                    state: EditBatchState::Waiting,
                });
            }
        }
        &self.items[before..]
    }

    pub fn run(
        &mut self,
        cancel: &Cancel,
        mut deliver: impl FnMut(&str) -> Result<String, EditDeliveryError>,
        mut changed: impl FnMut(&EditBatchItem),
    ) -> EditBatchSummary {
        for item in &mut self.items {
            if !matches!(item.state, EditBatchState::Waiting) {
                continue;
            }
            if !cancel.is_canceled() {
                item.state = EditBatchState::Running;
                changed(item);
                item.state = match deliver(&item.path) {
                    Ok(output) => EditBatchState::Done(output),
                    Err(e) if e.is_canceled() && cancel.is_canceled() => EditBatchState::Canceled,
                    Err(error) => EditBatchState::Failed(error),
                };
            } else {
                item.state = EditBatchState::Canceled;
            }
            changed(item);
        }
        self.summary()
    }

    pub fn summary(&self) -> EditBatchSummary {
        let mut summary = EditBatchSummary::default();
        for item in &self.items {
            match item.state {
                EditBatchState::Done(_) => summary.done += 1,
                EditBatchState::Failed(_) => summary.failed += 1,
                EditBatchState::Canceled => summary.canceled += 1,
                EditBatchState::Waiting | EditBatchState::Running => {}
            }
        }
        summary
    }
}
