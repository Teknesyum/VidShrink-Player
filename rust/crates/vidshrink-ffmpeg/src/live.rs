use std::collections::VecDeque;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use vidshrink_core::engine::plan::EncodePriority;

use crate::tools::spawn_with;

const POLL: Duration = Duration::from_millis(5);
const DRAIN: Duration = Duration::from_secs(2);
const TAIL_LINES: usize = 40;

pub struct Live {
    child: Child,
    stdin: Option<ChildStdin>,
    tail: Arc<Mutex<VecDeque<String>>>,
    readers: Vec<JoinHandle<()>>,
    code: Option<i32>,
}

fn each_line(pipe: impl Read, mut take: impl FnMut(&str)) {
    let mut pipe = BufReader::new(pipe);
    let mut line = Vec::new();
    loop {
        line.clear();
        match pipe.read_until(b'\n', &mut line) {
            Ok(0) => return,
            Ok(_) => take(String::from_utf8_lossy(&line).trim_end_matches(['\r', '\n'])),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return,
        }
    }
}

impl Live {
    pub fn start(
        program: &Path,
        args: &[String],
        priority: EncodePriority,
        on_stdout: impl FnMut(&str) + Send + 'static,
        mut on_stderr: impl FnMut(&str) + Send + 'static,
    ) -> io::Result<Self> {
        let mut child = spawn_with(program, args, priority, Stdio::piped())?;
        let stdin = child.stdin.take();
        let tail = Arc::new(Mutex::new(VecDeque::new()));
        let mut readers = Vec::new();
        if let Some(pipe) = child.stdout.take() {
            readers.push(thread::spawn(move || each_line(pipe, on_stdout)));
        }
        if let Some(pipe) = child.stderr.take() {
            let tail = Arc::clone(&tail);
            readers.push(thread::spawn(move || {
                each_line(pipe, |line| {
                    on_stderr(line);
                    let mut tail = tail.lock().unwrap_or_else(PoisonError::into_inner);
                    if tail.len() == TAIL_LINES {
                        tail.pop_front();
                    }
                    tail.push_back(line.to_owned());
                });
            }));
        }
        Ok(Self {
            child,
            stdin,
            tail,
            readers,
            code: None,
        })
    }

    pub fn id(&self) -> u32 {
        self.child.id()
    }

    pub fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| io::Error::from(io::ErrorKind::BrokenPipe))?;
        stdin.write_all(bytes)?;
        stdin.flush()
    }

    pub fn exit_code(&mut self) -> io::Result<Option<i32>> {
        if self.code.is_none()
            && let Some(status) = self.child.try_wait()?
        {
            self.stdin = None;
            let deadline = Instant::now() + DRAIN;
            while self.readers.iter().any(|reader| !reader.is_finished())
                && Instant::now() < deadline
            {
                thread::sleep(POLL);
            }
            self.code = Some(status.code().unwrap_or(-1));
        }
        Ok(self.code)
    }

    pub fn stderr_tail(&self) -> String {
        let tail = self.tail.lock().unwrap_or_else(PoisonError::into_inner);
        tail.iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn wait(&mut self, timeout: Duration) -> io::Result<Option<i32>> {
        let deadline = Instant::now() + timeout;
        loop {
            let code = self.exit_code()?;
            if code.is_some() || Instant::now() >= deadline {
                return Ok(code);
            }
            thread::sleep(POLL);
        }
    }

    pub fn finish(&mut self, timeout: Duration) -> io::Result<Option<i32>> {
        if self.exit_code()?.is_none() {
            let _ = self.write(b"q");
        }
        self.wait(timeout)
    }

    pub fn abort(&mut self, timeout: Duration) -> io::Result<()> {
        if self.exit_code()?.is_some() {
            return Ok(());
        }
        let killed = self.child.kill();
        match self.wait(timeout)? {
            Some(_) => Ok(()),
            None => killed.and(Err(io::ErrorKind::TimedOut.into())),
        }
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        let _ = self.abort(DRAIN);
    }
}
