use std::process::Command;

use super::{ADDR_VAR, RELAY_VAR, STORE_VAR, config};

const CHILD: &str = "tests::a_start_of_its_own_tells_its_faults";
const MARK: &str = "WATCHDOG_SETTING_CHILD";

#[test]
fn a_start_of_its_own_tells_its_faults() {
    if std::env::var_os(MARK).is_none() {
        return;
    }
    match config() {
        Ok(cfg) => println!("taken: {}", cfg.addr),
        Err(faults) => println!("refused: {}", faults.join("; ")),
    }
}

fn started(settings: &[(&str, &str)]) -> String {
    let output = Command::new(std::env::current_exe().unwrap_or_else(|error| panic!("{error}")))
        .args([CHILD, "--exact", "--nocapture"])
        .env_clear()
        .env(MARK, "1")
        .envs(settings.iter().copied())
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    assert!(output.status.success());
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn a_missing_an_empty_and_a_wrong_setting_are_each_refused_by_name() {
    let relay = (RELAY_VAR, "http://127.0.0.1:1");
    let addr = (ADDR_VAR, "127.0.0.1:0");
    let store = (STORE_VAR, "/tmp/store");
    let none = started(&[]);
    assert!(none.contains("refused: "), "{none}");
    for name in [RELAY_VAR, ADDR_VAR, STORE_VAR] {
        assert!(none.contains(name), "{none}");
    }
    let empty = started(&[relay, (ADDR_VAR, ""), store]);
    assert!(
        empty.contains("refused: ") && empty.contains(ADDR_VAR),
        "{empty}"
    );
    assert!(!empty.contains(STORE_VAR), "{empty}");
    let wrong = started(&[(RELAY_VAR, "ftp://relay"), addr, store]);
    assert!(wrong.contains("must be an http or https URL"), "{wrong}");
    let whole = started(&[relay, addr, store]);
    assert!(whole.contains("taken: 127.0.0.1:0"), "{whole}");
}
