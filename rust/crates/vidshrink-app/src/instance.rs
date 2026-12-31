use std::path::{Path, PathBuf};
use std::process::Command as ProcessCommand;
use std::sync::mpsc;

use vidshrink_ffmpeg::journal::is_alive;
use vidshrink_instance::SingleInstance;
use vidshrink_instance::channel::{self, CONNECT_TIMEOUT, REPLY_TIMEOUT};
use vidshrink_instance::control::{
    self, Command, ControlDispatcher, DEFAULT_TIMEOUT, Reply, errors,
};
use vidshrink_instance::window::{self, WindowSession};

use crate::storage::{QUEUE_FILE, SETTINGS_FILE};
use vidshrink_core::setup::lists::{SHRINK_FLAG, accepted_shrink_targets};
use vidshrink_core::shrink_request::{self, Problem as ShrinkProblem};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellShrink {
    pub target_megabytes: i32,
    pub paths: Vec<PathBuf>,
    pub missing: Vec<String>,
}

pub fn localize_shrink_request_problem(problem: ShrinkProblem) -> String {
    let key = match problem {
        ShrinkProblem::NoTarget => "rust.ui.shrink_request.no_target",
        ShrinkProblem::TargetNotANumber => "rust.ui.shrink_request.not_number",
        ShrinkProblem::TargetNotPositive => "rust.ui.shrink_request.not_positive",
        ShrinkProblem::TargetNotInQuickList => "rust.ui.shrink_request.not_in_quick_list",
        ShrinkProblem::NoPath => "rust.ui.shrink_request.no_path",
    };
    crate::i18n::tr(key)
}

pub fn parse_shell_shrink_request(args: &[String]) -> Option<Result<ShellShrink, String>> {
    let flag = args.iter().position(|a| a == SHRINK_FLAG)?;
    let targets: Vec<i32> = accepted_shrink_targets()
        .into_iter()
        .filter_map(|t| i32::try_from(t).ok())
        .collect();
    let is_file = |p: &str| Path::new(p).is_file();
    Some(
        shrink_request::resolve(args, &targets, is_file)
            .map(|first| {
                let (paths, missing) = scan_paths(&args[flag + 2..], is_file);
                ShellShrink {
                    target_megabytes: first.target_megabytes,
                    paths,
                    missing,
                }
            })
            .map_err(localize_shrink_request_problem),
    )
}

fn scan_paths(args: &[String], is_file: impl Fn(&str) -> bool) -> (Vec<PathBuf>, Vec<String>) {
    let mut found = Vec::new();
    let mut missing = Vec::new();
    let mut start = 0;
    while start < args.len() {
        let hit = (start + 1..=args.len()).rev().find_map(|end| {
            let joined = args[start..end].join(" ");
            let path = joined.trim().trim_matches('"');
            (!path.is_empty() && is_file(path)).then(|| (end, PathBuf::from(path)))
        });
        if let Some((end, path)) = hit {
            found.push(path);
            start = end;
        } else {
            let token = args[start].trim().trim_matches('"');
            if !token.is_empty() {
                missing.push(token.to_owned());
            }
            start += 1;
        }
    }
    (found, missing)
}

pub enum InstanceCommand {
    OpenPaths(Vec<String>),
    Control {
        command: Command,
        reply: mpsc::Sender<Reply>,
    },
}

pub struct InstanceBridge {
    _single_instance: Option<SingleInstance>,
    window_session: Option<WindowSession>,
    settings_file: PathBuf,
    storage_dir: PathBuf,
    rx: mpsc::Receiver<InstanceCommand>,
}

impl InstanceBridge {
    pub fn settings_file(&self) -> &Path {
        self.window_session
            .as_ref()
            .map(WindowSession::settings_file)
            .unwrap_or(&self.settings_file)
    }

    pub fn storage_dir(&self) -> &Path {
        &self.storage_dir
    }

    pub fn window_dir(&self) -> &Path {
        self.settings_file().parent().unwrap_or(&self.storage_dir)
    }

    pub fn is_extra_window(&self) -> bool {
        self.window_session.is_some()
    }

    pub fn try_recv(&self) -> Option<InstanceCommand> {
        self.rx.try_recv().ok()
    }
}

pub enum StartupDecision {
    Forwarded,
    Launch {
        initial_targets: Vec<String>,
        bridge: Box<InstanceBridge>,
    },
}

pub fn collect_media_args(args: &[String]) -> Vec<String> {
    if args.iter().any(|a| a == SHRINK_FLAG) {
        return window::without(args.iter().skip(1).cloned().collect());
    }
    let stripped = window::without(args.iter().skip(1).cloned().collect());
    stripped
        .into_iter()
        .filter(|a| !a.starts_with("--"))
        .map(|a| {
            if vidshrink_core::media_address::is_address(&a) {
                return a;
            }
            std::path::absolute(&a).map_or(a, |p| p.to_string_lossy().into_owned())
        })
        .collect()
}

pub fn startup(args: &[String], base_storage_dir: &Path) -> StartupDecision {
    let new_window = window::requested(args);
    let control_enabled = control::requested(args);
    let media_args = collect_media_args(args);
    let base_settings = base_storage_dir.join(SETTINGS_FILE);

    if new_window {
        let (_tx, rx) = mpsc::channel();
        let session =
            WindowSession::enter(&base_settings, std::process::id(), &[QUEUE_FILE], is_alive).ok();
        return StartupDecision::Launch {
            initial_targets: media_args,
            bridge: Box::new(InstanceBridge {
                _single_instance: None,
                window_session: session,
                settings_file: base_settings,
                storage_dir: base_storage_dir.to_path_buf(),
                rx,
            }),
        };
    }

    let channel_name = channel::default_channel();
    let mut single = SingleInstance::new(&channel_name);
    if !single.is_owner() && single.forward(&media_args, CONNECT_TIMEOUT, REPLY_TIMEOUT) {
        return StartupDecision::Forwarded;
    }

    let (tx, rx) = mpsc::channel();
    if single.is_owner() {
        let tx_open = tx.clone();
        let tx_cmd = tx;
        let dispatcher = ControlDispatcher::new(
            move || control_enabled,
            move |command| {
                let (reply_tx, reply_rx) = mpsc::channel();
                if tx_cmd
                    .send(InstanceCommand::Control {
                        command,
                        reply: reply_tx,
                    })
                    .is_err()
                {
                    return Reply::failure(errors::UNREACHABLE, None);
                }
                reply_rx
                    .recv_timeout(DEFAULT_TIMEOUT)
                    .unwrap_or_else(|_| Reply::failure(errors::TIMEOUT, None))
            },
        );
        let _ = single.start_listening(
            move |paths| tx_open.send(InstanceCommand::OpenPaths(paths)).is_ok(),
            Some(dispatcher),
        );
    }

    StartupDecision::Launch {
        initial_targets: media_args,
        bridge: Box::new(InstanceBridge {
            _single_instance: Some(single),
            window_session: None,
            settings_file: base_settings,
            storage_dir: base_storage_dir.to_path_buf(),
            rx,
        }),
    }
}

pub fn spawn_new_window(target: Option<&str>) -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let args = window::arguments(target);
    ProcessCommand::new(exe).args(args).spawn().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::AppSettings;
    use std::time::Duration;
    use vidshrink_instance::control::{ControlHost, Request, Status};

    #[test]
    fn window_session_isolates_settings_file_per_window() {
        let root = std::env::temp_dir().join(format!("vidshrink-ws-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("mkdir");
        let base_settings = root.join(SETTINGS_FILE);
        let base = AppSettings {
            volume: 85.0,
            ..AppSettings::default()
        };
        base.save_to_file(&base_settings).expect("save base");

        let session = WindowSession::enter(&base_settings, 424_242, &[], |_| true)
            .expect("enter window session");
        assert_ne!(session.settings_file(), base_settings.as_path());
        assert!(session.settings_file().is_file());

        let mut isolated = AppSettings::load_from_file(session.settings_file());
        assert_eq!(isolated.volume, 85.0);
        isolated.volume = 40.0;
        isolated
            .save_to_file(session.settings_file())
            .expect("save isolated");

        let reloaded_base = AppSettings::load_from_file(&base_settings);
        assert_eq!(reloaded_base.volume, 85.0);
        drop(session);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn extra_window_keeps_projects_and_presets_in_the_shared_folder() {
        let base = std::env::temp_dir().join(format!("vidshrink-pencere-{}", std::process::id()));
        std::fs::create_dir_all(&base).expect("dir");
        std::fs::write(base.join(SETTINGS_FILE), "{}").expect("settings");
        std::fs::write(base.join(QUEUE_FILE), "{}").expect("queue");
        let args = [
            "app",
            window::FLAG,
            "klip.mp4",
            "https://example.com/a.m3u8",
        ];
        let decision = startup(&args.map(str::to_owned), &base);
        let StartupDecision::Launch {
            initial_targets,
            bridge,
        } = decision
        else {
            panic!("yeni pencere iletildi");
        };
        assert!(Path::new(&initial_targets[0]).is_absolute());
        assert_eq!(initial_targets[1], "https://example.com/a.m3u8");
        assert!(bridge.is_extra_window());
        assert_eq!(bridge.storage_dir(), base);
        let window_dir = bridge.window_dir().to_path_buf();
        assert_ne!(window_dir, base);
        assert!(window_dir.join(SETTINGS_FILE).is_file());
        assert!(!window_dir.join(QUEUE_FILE).exists());
        drop(bridge);
        assert!(!window_dir.exists());
        assert!(base.join(QUEUE_FILE).is_file());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn single_instance_forwards_paths_and_handles_control_status() {
        let channel = format!("test-ag-{}", std::process::id());
        let mut owner = SingleInstance::new(&channel);
        assert!(owner.is_owner());
        let (tx, rx) = mpsc::channel::<Vec<String>>();

        struct DummyHost;
        impl ControlHost for DummyHost {
            fn status(&self) -> Status {
                Status {
                    playing: true,
                    position_seconds: 12.5,
                    ..Status::default()
                }
            }
            fn play(&mut self) -> bool {
                true
            }
            fn pause(&mut self) -> bool {
                true
            }
            fn seek(&mut self, _seconds: f64) -> bool {
                true
            }
            fn open(&mut self, _path: &str) -> Reply {
                Reply::success(self.status())
            }
            fn start_recording(&mut self) -> Reply {
                Reply::failure(errors::UNSUPPORTED, None)
            }
            fn stop_recording(&mut self) -> Reply {
                Reply::failure(errors::UNSUPPORTED, None)
            }
            fn submit_shrink(&mut self, _path: &str, _target_mb: u32) -> bool {
                true
            }
        }

        let dispatcher = ControlDispatcher::new(
            || true,
            |cmd| {
                let mut host = DummyHost;
                control::run(&mut host, &cmd, |_| true)
            },
        );
        owner
            .start_listening(move |paths| tx.send(paths).is_ok(), Some(dispatcher))
            .expect("listen");

        let secondary = SingleInstance::new(&channel);
        assert!(!secondary.is_owner());
        let forwarded = secondary.forward(
            &["https://example.com/stream.m3u8".to_string()],
            Duration::from_secs(2),
            Duration::from_secs(2),
        );
        assert!(forwarded);
        let received = rx
            .recv_timeout(Duration::from_secs(2))
            .expect("receive forwarded");
        assert_eq!(
            received,
            vec!["https://example.com/stream.m3u8".to_string()]
        );

        let reply = control::send(
            &channel,
            &Request::from(Command::Status),
            Duration::from_secs(2),
            Duration::from_secs(2),
        );
        assert!(reply.ok);
        assert_eq!(reply.status.expect("status").position_seconds, 12.5);
    }

    #[test]
    fn shell_shrink_request_resolves_valid_and_explains_invalid() {
        let dir = std::env::temp_dir().join(format!("vidshrink-shrink-req-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        let clip = dir.join("demo clip.mp4");
        std::fs::write(&clip, b"fake").expect("write");

        let valid_args = vec![
            "app".to_string(),
            SHRINK_FLAG.to_string(),
            "25".to_string(),
            clip.to_string_lossy().into_owned(),
        ];
        let req = parse_shell_shrink_request(&valid_args)
            .expect("some")
            .expect("valid");
        assert_eq!(req.target_megabytes, 25);
        assert_eq!(req.paths, vec![clip.clone()]);

        let second = dir.join("second.mp4");
        std::fs::write(&second, b"fake").expect("write");
        let many = [
            SHRINK_FLAG,
            "20",
            &dir.join("demo").to_string_lossy(),
            "clip.mp4",
            "gone.mp4",
            &second.to_string_lossy(),
        ]
        .map(str::to_owned);
        let req = parse_shell_shrink_request(&many)
            .expect("some")
            .expect("menu target");
        assert_eq!(req.target_megabytes, 20);
        assert_eq!(req.paths, vec![clip.clone(), second]);
        assert_eq!(req.missing, vec!["gone.mp4".to_owned()]);

        let bad_target = vec![
            "app".to_string(),
            SHRINK_FLAG.to_string(),
            "999".to_string(),
            clip.to_string_lossy().into_owned(),
        ];
        let err = parse_shell_shrink_request(&bad_target)
            .expect("some")
            .expect_err("must reject target outside quick list");
        assert!(!err.is_empty());

        let missing_file = vec![
            "app".to_string(),
            SHRINK_FLAG.to_string(),
            "16".to_string(),
            dir.join("missing.mp4").to_string_lossy().into_owned(),
        ];
        let err2 = parse_shell_shrink_request(&missing_file)
            .expect("some")
            .expect_err("must reject missing file");
        assert!(!err2.is_empty());

        assert!(parse_shell_shrink_request(&["app".into(), "a.mp4".into()]).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
