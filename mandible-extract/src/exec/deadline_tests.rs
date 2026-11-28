//! Real spawn regressions, isolated behind a five-second namespace watchdog.

use super::{containment, run_inert, InertArgv};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

const ROLE: &str = "MANDIBLE_DEADLINE_TEST_WORKER";
const TEST: &str = "exec::deadline_tests::namespace_probes_bound_pipes_and_reap_orphans";

#[test]
fn namespace_probes_bound_pipes_and_reap_orphans() {
    if std::env::var_os(ROLE).is_some() {
        if !containment::is_contained() {
            panic!("{}", containment::enter_or_refuse());
        }
        assert_eq!(std::process::id(), 1);
        let stat = std::fs::read_to_string("/proc/self/stat").unwrap();
        assert!(stat.starts_with("1 "), "procfs uses host PIDs: {stat}");
        run_hang_cases();
        orphan_zombies_have_no_environment();
        owned_child_status_is_not_stolen();
        return;
    }
    let status = Command::new("timeout")
        .args(["--signal=KILL", "5s"])
        .arg(std::env::current_exe().unwrap())
        .args(["--exact", TEST, "--nocapture", "--test-threads=1"])
        .env(ROLE, "1")
        .env_remove(containment::CONTAINED_ENV_VAR)
        .status()
        .unwrap();
    assert!(
        status.success(),
        "bounded namespace worker failed: {status}"
    );
}

#[test]
fn inherited_host_procfs_still_reaps_namespace_children() {
    if std::env::var(ROLE).as_deref() == Ok("inherited") {
        assert_eq!(std::process::id(), 1);
        let stat = std::fs::read_to_string("/proc/self/stat").unwrap();
        assert!(!stat.starts_with("1 "), "fixture must retain host procfs");
        run_hang_cases();
        orphan_zombies_have_no_environment();
        owned_child_status_is_not_stolen();
        return;
    }
    let status = Command::new("timeout")
        .args([
            "--signal=KILL",
            "5s",
            "unshare",
            "--user",
            "--map-root-user",
            "--pid",
            "--mount",
            "--fork",
            "--",
        ])
        .arg(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "exec::deadline_tests::inherited_host_procfs_still_reaps_namespace_children",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(ROLE, "inherited")
        .status()
        .unwrap();
    assert!(status.success(), "inherited-procfs worker failed: {status}");
}

fn write_shim(dir: &Path, body: &str) -> std::path::PathBuf {
    let path = dir.join("probe");
    let body = body.replace(
        "echo $$",
        "read -r proc_pid _ < /proc/self/stat; echo $$ $proc_pid",
    );
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn recorded_pids(path: &Path) -> (i32, i32) {
    let record = std::fs::read_to_string(path).unwrap();
    let mut ids = record.split_whitespace();
    (
        ids.next().unwrap().parse().unwrap(),
        ids.next().unwrap().parse().unwrap(),
    )
}

fn assert_gone(pid: i32) {
    assert!(
        !Path::new(&format!("/proc/{pid}")).exists(),
        "probe left a live process or zombie: {pid}"
    );
}

fn run_hang_cases() {
    for body in [
        "echo $$ > \"$0.pid\"; trap '' TERM; while :; do sleep 30; done",
        "sh -c 'echo $$ > \"$1\"; exec sleep 30' sh \"$0.pid\" &",
        "case $1 in -daemon) echo $$ > \"$0.pid\"; exec sleep 30;; *) exec nohup \"$0\" -daemon 2>&1 >/dev/null & ;; esac",
        "setsid sh -c 'echo $$ > \"$1\"; exec sleep 30' sh \"$0.pid\" &\nwhile [ ! -s \"$0.pid\" ]; do sleep 0.01; done",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let shim = write_shim(dir.path(), body);
        let start = Instant::now();
        let out = run_inert(&shim, &InertArgv::HelpLong, Duration::from_millis(150)).unwrap();
        assert!(out.timed_out, "open probe pipes must hit the deadline: {body}");
        assert!(start.elapsed() < Duration::from_secs(1), "probe exceeded grace: {body}");
        assert_gone(recorded_pids(&shim.with_extension("pid")).1);
    }
    unattributed_pipe_still_has_a_deadline();
}

fn unattributed_pipe_still_has_a_deadline() {
    let dir = tempfile::tempdir().unwrap();
    let shim = write_shim(
        dir.path(),
        "setsid env -u MANDIBLE_PROBE_ID sh -c 'echo $$ > \"$1\"; exec sleep 2' sh \"$0.pid\" &\nwhile [ ! -s \"$0.pid\" ]; do sleep 0.01; done",
    );
    let start = Instant::now();
    let out = run_inert(&shim, &InertArgv::HelpLong, Duration::from_millis(150)).unwrap();
    let elapsed = start.elapsed();
    let pid = recorded_pids(&shim.with_extension("pid")).0;
    // This survivor deliberately erased attribution; the test owns its recorded PID.
    let _ = nix::sys::signal::kill(
        nix::unistd::Pid::from_raw(pid),
        nix::sys::signal::Signal::SIGKILL,
    );
    let _ = nix::sys::wait::waitpid(nix::unistd::Pid::from_raw(pid), None);
    assert!(out.timed_out, "an escaped writer must not report success");
    assert!(
        elapsed < Duration::from_secs(1),
        "reader waited for EOF: {elapsed:?}"
    );
}

fn orphan_zombies_have_no_environment() {
    let dir = tempfile::tempdir().unwrap();
    let shim = write_shim(
        dir.path(),
        "sh -c 'sh -c '\\''echo $$ > \"$1\"; sleep 0.02; exit 0'\\'' sh \"$1\" & exit 0' sh \"$0.pid\"\nsleep 0.08\nread -r pid proc_pid < \"$0.pid\"\nawk '{print $3}' /proc/$proc_pid/stat > \"$0.state\"\ncat /proc/$proc_pid/environ > \"$0.envsize\" 2>/dev/null || :",
    );
    let out = run_inert(&shim, &InertArgv::HelpLong, Duration::from_millis(200)).unwrap();
    assert!(!out.timed_out);
    assert_eq!(
        std::fs::read_to_string(shim.with_extension("state"))
            .unwrap()
            .trim(),
        "Z"
    );
    assert!(std::fs::read(shim.with_extension("envsize"))
        .unwrap()
        .is_empty());
    assert_gone(recorded_pids(&shim.with_extension("pid")).1);
}

fn owned_child_status_is_not_stolen() {
    let (mut child, _owner) =
        super::children::spawn(Command::new("sh").args(["-c", "exit 7"])).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let shim = write_shim(dir.path(), "sleep 0.05; echo done");
    let out = run_inert(&shim, &InertArgv::HelpLong, Duration::from_millis(200)).unwrap();
    assert!(!out.timed_out);
    assert_eq!(child.wait().unwrap().code(), Some(7));
}
