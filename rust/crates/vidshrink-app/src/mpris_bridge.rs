use vidshrink_instance::control::{Command, Reply};

pub const MPRIS_ENV: &str = "VIDSHRINK_MPRIS";

pub fn should_start_mpris(is_bench: bool, media_controls: bool, env_switch: Option<&str>) -> bool {
    !is_bench && media_controls && env_switch.map(str::trim) != Some("0")
}

pub struct ReplyChannel(
    #[cfg(target_os = "linux")] tokio::sync::oneshot::Sender<Reply>,
    #[cfg(not(target_os = "linux"))] std::sync::mpsc::Sender<Reply>,
);

impl ReplyChannel {
    pub fn send(self, reply: Reply) {
        let _ = self.0.send(reply);
    }
}

#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
pub enum MprisCommand {
    Control {
        command: Command,
        reply: ReplyChannel,
    },
    Raise,
}

#[cfg(target_os = "linux")]
mod imp {
    use super::{MprisCommand, ReplyChannel};
    use async_trait::async_trait;
    use std::sync::{Arc, mpsc};
    use std::thread::{self, JoinHandle};
    use std::time::Duration;
    use vidshrink_instance::control::{Command, DEFAULT_TIMEOUT, Reply, errors};
    use vidshrink_mpris::server::{Player, Server};

    const SHUTDOWN_WAIT: Duration = Duration::from_secs(2);

    struct AppMprisPlayer {
        tx: mpsc::Sender<MprisCommand>,
    }

    #[async_trait]
    impl Player for AppMprisPlayer {
        async fn execute(&self, command: Command) -> Reply {
            let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
            if self
                .tx
                .send(MprisCommand::Control {
                    command,
                    reply: ReplyChannel(reply_tx),
                })
                .is_err()
            {
                return Reply::failure(errors::UNREACHABLE, None);
            }
            match tokio::time::timeout(DEFAULT_TIMEOUT, reply_rx).await {
                Ok(Ok(reply)) => reply,
                Ok(Err(_)) => Reply::failure(errors::UNREACHABLE, None),
                Err(_) => Reply::failure(errors::TIMEOUT, None),
            }
        }

        fn raise(&self) {
            let _ = self.tx.send(MprisCommand::Raise);
        }
    }

    pub struct MprisBridge {
        rx: mpsc::Receiver<MprisCommand>,
        stop_tx: Option<tokio::sync::oneshot::Sender<()>>,
        done_rx: Option<mpsc::Receiver<()>>,
        thread: Option<JoinHandle<()>>,
    }

    impl MprisBridge {
        pub fn start(secondary: bool) -> Option<Self> {
            let (tx, rx) = mpsc::channel();
            let (stop_tx, stop_rx) = tokio::sync::oneshot::channel();
            let (done_tx, done_rx) = mpsc::channel();
            let handle = thread::Builder::new()
                .name("vidshrink-mpris".to_string())
                .spawn(move || {
                    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                    else {
                        let _ = done_tx.send(());
                        return;
                    };
                    rt.block_on(async move {
                        let player: Arc<dyn Player> = Arc::new(AppMprisPlayer { tx });
                        if let Some(server) = Server::start(player, secondary).await {
                            let _ = stop_rx.await;
                            let _ = server.shutdown().await;
                        }
                    });
                    let _ = done_tx.send(());
                })
                .ok()?;
            Some(Self {
                rx,
                stop_tx: Some(stop_tx),
                done_rx: Some(done_rx),
                thread: Some(handle),
            })
        }

        pub fn try_recv(&self) -> Option<MprisCommand> {
            self.rx.try_recv().ok()
        }

        pub fn shutdown(&mut self) {
            if let Some(tx) = self.stop_tx.take() {
                let _ = tx.send(());
            }
            if let Some(done) = self.done_rx.take()
                && done.recv_timeout(SHUTDOWN_WAIT).is_ok()
                && let Some(handle) = self.thread.take()
            {
                let _ = handle.join();
            }
        }
    }

    impl Drop for MprisBridge {
        fn drop(&mut self) {
            self.shutdown();
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod imp {
    use super::MprisCommand;

    pub struct MprisBridge;

    impl MprisBridge {
        pub fn start(_secondary: bool) -> Option<Self> {
            None
        }

        pub fn try_recv(&self) -> Option<MprisCommand> {
            None
        }

        pub fn shutdown(&mut self) {}
    }
}

pub use imp::MprisBridge;

#[cfg(test)]
mod tests {
    use super::*;
    use vidshrink_instance::control::Status;

    #[test]
    fn should_start_mpris_respects_bench_setting_and_env() {
        assert!(should_start_mpris(false, true, None));
        assert!(should_start_mpris(false, true, Some("1")));
        assert!(!should_start_mpris(true, true, None));
        assert!(!should_start_mpris(false, false, None));
        assert!(!should_start_mpris(false, true, Some("0")));
        assert!(!should_start_mpris(false, true, Some(" 0 ")));
    }

    #[cfg(not(target_os = "linux"))]
    #[test]
    fn mpris_command_channel_roundtrips_control_and_raise() {
        let (tx, rx) = std::sync::mpsc::channel();
        let (reply_tx, reply_rx) = std::sync::mpsc::channel();
        tx.send(MprisCommand::Control {
            command: Command::Status,
            reply: ReplyChannel(reply_tx),
        })
        .expect("send control");
        tx.send(MprisCommand::Raise).expect("send raise");

        match rx.recv().expect("recv control") {
            MprisCommand::Control { command, reply } => {
                assert!(matches!(command, Command::Status));
                reply.send(Reply::success(Status {
                    playing: true,
                    ..Status::default()
                }));
            }
            MprisCommand::Raise => panic!("expected control"),
        }
        let reply = reply_rx.recv().expect("recv reply");
        assert!(reply.ok);
        assert!(reply.status.expect("status").playing);

        assert!(matches!(
            rx.recv().expect("recv raise"),
            MprisCommand::Raise
        ));
    }
}
