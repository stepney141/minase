//! Temporary probe of nextest's timeout and process-group termination.

use std::os::unix::process::CommandExt;
use std::process::Command;

#[test]
fn nextest_timeout_terminates_sleep_child() {
    let mut child = Command::new("sleep")
        .arg0("minase-nextest-timeout-probe-sleep")
        .arg("600")
        .spawn()
        .expect("start sleep child");
    eprintln!("sleep child pid: {}", child.id());
    child.wait().expect("wait for sleep child");
}
