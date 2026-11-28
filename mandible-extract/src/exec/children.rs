//! Keep owned child statuses separate from adopted orphan zombies (§6 rule 4).

use std::collections::BTreeMap;
use std::process::{Child, Command};
use std::sync::{Mutex, MutexGuard};

static OWNED: Mutex<BTreeMap<u32, usize>> = Mutex::new(BTreeMap::new());

pub(super) struct ChildOwner(u32);

fn owned() -> MutexGuard<'static, BTreeMap<u32, usize>> {
    OWNED.lock().unwrap_or_else(|e| e.into_inner())
}

/// Register under the same lock that protects orphan waits, before a child can exit.
pub(super) fn spawn(cmd: &mut Command) -> std::io::Result<(Child, ChildOwner)> {
    let mut owned = owned();
    let child = cmd.spawn()?;
    *owned.entry(child.id()).or_default() += 1;
    let owner = ChildOwner(child.id());
    Ok((child, owner))
}

impl Drop for ChildOwner {
    fn drop(&mut self) {
        let mut owned = owned();
        if let Some(count) = owned.get_mut(&self.0) {
            *count -= 1;
            if *count == 0 {
                owned.remove(&self.0);
            }
        }
    }
}

/// Wait only for known zombies without an outstanding `Child` owner.
#[cfg(target_os = "linux")]
pub(super) fn reap_zombies(pids: &[i32]) -> usize {
    use nix::sys::wait::{waitpid, WaitPidFlag, WaitStatus};
    use nix::unistd::Pid;

    let owned = owned();
    pids.iter()
        .filter(|pid| !owned.contains_key(&(**pid as u32)))
        .filter(|pid| {
            matches!(
                waitpid(Pid::from_raw(**pid), Some(WaitPidFlag::WNOHANG)),
                Ok(WaitStatus::Exited(..) | WaitStatus::Signaled(..))
            )
        })
        .count()
}
