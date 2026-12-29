use std::io;
use std::time::Duration;

use vidshrink_core::setup::Texts;

use crate::host::{Holder, Host};
use crate::{Result, SetupError};

pub const ATTEMPTS: u32 = 6;
pub const FIRST_DELAY: u64 = 200;
pub const HOLDER_WAIT: Duration = Duration::from_secs(120);
const CLOSE_WAIT: Duration = Duration::from_secs(5);

pub fn run(
    root: &str,
    host: &Host,
    texts: Texts,
    mut operation: impl FnMut() -> io::Result<()>,
) -> Result<()> {
    let mut delay = FIRST_DELAY;
    let mut waited = 0;
    let mut rounds = 0;
    let mut last = String::new();
    let mut succeeded = |last: &mut String| match operation() {
        Ok(()) => true,
        Err(e) => {
            *last = e.to_string();
            false
        }
    };
    for attempt in 1..=ATTEMPTS {
        if succeeded(&mut last) {
            return Ok(());
        }
        let holders = (host.holders)(root);
        rounds = if holders.is_empty() { 0 } else { rounds + 1 };
        if rounds >= 2 {
            let seconds = host.holder_wait.as_secs();
            (host.log)(&texts.with("setup.lock.waiting", &[&names(&holders), &seconds]));
            for holder in &holders {
                let _ = holder.kill();
            }
            for holder in &holders {
                holder.wait(host.holder_wait);
            }
            let still = (host.holders)(root);
            if !still.is_empty() {
                return Err(SetupError::Message(
                    texts.with("setup.lock.still-open", &[&seconds, &names(&still), &root]),
                ));
            }
            rounds = 0;
            if succeeded(&mut last) {
                return Ok(());
            }
        }
        if attempt < ATTEMPTS {
            (host.log)(&texts.with("setup.lock.retry", &[&delay, &attempt, &ATTEMPTS]));
            (host.delay)(Duration::from_millis(delay));
            waited += delay;
            delay *= 2;
        }
    }
    Err(SetupError::Message(texts.with(
        "setup.lock.failed",
        &[&ATTEMPTS, &waited, &root, &last],
    )))
}

pub fn close_holders(root: &str, host: &Host) {
    for holder in (host.holders)(root) {
        if holder.kill().is_ok() {
            holder.wait(CLOSE_WAIT);
        }
    }
}

fn names(holders: &[Box<dyn Holder>]) -> String {
    holders
        .iter()
        .map(|h| format!("{} (PID {})", h.name(), h.id()))
        .collect::<Vec<_>>()
        .join(", ")
}
