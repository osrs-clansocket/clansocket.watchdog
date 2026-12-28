use std::net::TcpListener;
use std::process::Command;

use super::{ADDR_VAR, RELAY_VAR, STORE_VAR, begun, config};

const CHILD: &str = "tests::a_start_of_its_own_tells_its_faults";
const ENDING: &str = "tests::a_start_of_its_own_tells_its_ending";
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

#[test]
fn a_start_of_its_own_tells_its_ending() {
    if std::env::var_os(MARK).is_some() {
        println!("ended: {}", begun(false).number());
    }
}

fn started(settings: &[(&str, &str)]) -> String {
    told(CHILD, settings)
}

fn told(child: &str, settings: &[(&str, &str)]) -> String {
    let output = Command::new(std::env::current_exe().unwrap_or_else(|error| panic!("{error}")))
        .args([child, "--exact", "--nocapture"])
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

#[test]
fn a_refused_setting_a_closed_store_and_a_taken_port_each_end_with_their_code()
-> Result<(), Box<dyn std::error::Error>> {
    let relay = (RELAY_VAR, "http://127.0.0.1:1");
    let held = TcpListener::bind("127.0.0.1:0")?;
    let taken = held.local_addr()?.to_string();
    let program = std::env::current_exe()?.display().to_string();
    let folder = std::env::temp_dir().join(format!("watchdog.ending.{}", std::process::id()));
    let store = folder.display().to_string();
    let wrong = told(ENDING, &[(RELAY_VAR, "ftp://relay")]);
    let closed = told(
        ENDING,
        &[relay, (ADDR_VAR, "127.0.0.1:0"), (STORE_VAR, &program)],
    );
    let busy = told(ENDING, &[relay, (ADDR_VAR, &taken), (STORE_VAR, &store)]);
    std::fs::remove_dir_all(&folder)?;
    assert!(wrong.contains("ended: 2"), "{wrong}");
    assert!(closed.contains("ended: 1"), "{closed}");
    assert!(busy.contains("ended: 1"), "{busy}");
    Ok(())
}
