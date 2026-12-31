use crate::setup::lists::SHRINK_FLAG;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShrinkRequest {
    pub target_megabytes: i32,
    pub path: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    NoTarget,
    TargetNotANumber,
    TargetNotPositive,
    TargetNotInQuickList,
    NoPath,
}

pub fn resolve(
    args: &[String],
    quick_targets: &[i32],
    mut is_file: impl FnMut(&str) -> bool,
) -> Result<ShrinkRequest, Problem> {
    let index = args
        .iter()
        .position(|arg| arg == SHRINK_FLAG)
        .ok_or(Problem::NoTarget)?;
    let token = args.get(index + 1).ok_or(Problem::NoTarget)?;
    let target_megabytes = token
        .trim()
        .trim_end_matches('\0')
        .parse()
        .map_err(|_| Problem::TargetNotANumber)?;
    validate_target(target_megabytes, quick_targets)?;
    let rest = &args[index + 2..];
    for start in 0..rest.len() {
        for end in ((start + 1)..=rest.len()).rev() {
            let candidate = rest[start..end].join(" ");
            let path = candidate.trim().trim_matches('"');
            if !path.is_empty() && is_file(path) {
                return Ok(ShrinkRequest {
                    target_megabytes,
                    path: path.to_owned(),
                });
            }
        }
    }
    Err(Problem::NoPath)
}

fn validate_target(target: i32, quick_targets: &[i32]) -> Result<(), Problem> {
    if target <= 0 {
        return Err(Problem::TargetNotPositive);
    }
    if !quick_targets.contains(&target) {
        return Err(Problem::TargetNotInQuickList);
    }
    Ok(())
}

pub fn check(
    request: &ShrinkRequest,
    quick_targets: &[i32],
    is_file: impl FnOnce(&str) -> bool,
) -> Result<(), Problem> {
    validate_target(request.target_megabytes, quick_targets)?;
    if request.path.trim().is_empty() || !is_file(&request.path) {
        return Err(Problem::NoPath);
    }
    Ok(())
}

pub fn shell_arguments(request: &ShrinkRequest) -> [String; 3] {
    [
        SHRINK_FLAG.to_owned(),
        request.target_megabytes.to_string(),
        request.path.clone(),
    ]
}
