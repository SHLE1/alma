//! This computer, as its owner calls it.

use std::process::Command;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Machine {
    pub name: String,
    pub laptop: bool,
}

fn say(cmd: &str, args: &[&str]) -> String {
    Command::new(cmd).args(args).output().ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned()).unwrap_or_default()
}

/// Asks the system; not for the UI thread.
#[cfg(target_os = "macos")]
pub fn read() -> Machine {
    // Apple silicon tells its product's name here; an Intel Mac has it in its model.
    let product = say("/usr/sbin/ioreg", &["-rd1", "-n", "product"]);
    let named = product.lines().any(|l| l.contains("\"product-name\"") && l.contains("MacBook"));
    let laptop = named || say("/usr/sbin/sysctl", &["-n", "hw.model"]).starts_with("MacBook");
    let name = say("/usr/sbin/scutil", &["--get", "ComputerName"]);
    Machine { name: if name.is_empty() { say("/bin/hostname", &["-s"]) } else { name }, laptop }
}

#[cfg(not(target_os = "macos"))]
pub fn read() -> Machine {
    let chassis = std::fs::read_to_string("/sys/class/dmi/id/chassis_type").unwrap_or_default();
    Machine { name: say("hostname", &[]), laptop: matches!(chassis.trim(), "8" | "9" | "10" | "14" | "31" | "32") }
}
