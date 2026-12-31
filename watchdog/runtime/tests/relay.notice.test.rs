use std::error::Error;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::thread;
use std::time::Duration;

use super::{Watch, run};
use crate::history_types::WatchdogFacts;
use crate::process_signal::{ALIVE, READY};
use crate::relay_reader::CounterProbe;
use crate::store_writer::Store;

type Outcome = Result<(), Box<dyn Error>>;

const PAUSE: Duration = Duration::from_millis(1);
const QUIET: Duration = Duration::from_millis(400);
const PATIENCE: Duration = Duration::from_secs(20);

fn watched(name: &str) -> Result<(Watch, CounterProbe, PathBuf), Box<dyn Error>> {
    let process = std::process::id();
    let dir = std::env::temp_dir().join(format!("clansocket.watchdog-{name}-{process}"));
    let watch = Watch {
        store: Mutex::new(Store::open(&dir)?),
        facts: Mutex::new(WatchdogFacts {
            version: "test",
            started_at_ms: 0,
            last_probe_ms: None,
            last_probe_ok: None,
        }),
    };
    let probe = CounterProbe::new("http://127.0.0.1:1", Duration::from_secs(1));
    Ok((watch, probe, dir))
}

#[test]
fn the_first_round_says_ready_and_each_round_says_alive() -> Outcome {
    let (watch, probe, dir) = watched("rounds")?;
    let stop = AtomicBool::new(false);
    let mut heard = Vec::new();
    run(&watch, &probe, PAUSE, &stop, |state| {
        heard.push(state.to_string());
        stop.store(heard.len() == 4, Ordering::Relaxed);
    })?;
    assert_eq!(heard, [READY, ALIVE, ALIVE, ALIVE]);
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_round_that_hangs_says_nothing_until_it_goes_on() -> Outcome {
    let (watch, probe, dir) = watched("stalled")?;
    let stop = AtomicBool::new(false);
    let (says, hears) = channel();
    let (frees, waits) = channel::<()>();
    thread::scope(|scope| -> Outcome {
        let (watch, probe, stopped) = (&watch, &probe, &stop);
        scope.spawn(move || {
            run(watch, probe, PAUSE, stopped, |state| {
                let _ = says.send(state.to_string());
                let _ = waits.recv_timeout(PATIENCE);
            })
        });
        assert_eq!(hears.recv_timeout(PATIENCE)?, READY);
        frees.send(())?;
        assert_eq!(hears.recv_timeout(PATIENCE)?, ALIVE);
        let held = watch.store.lock().map_err(|error| error.to_string())?;
        frees.send(())?;
        assert!(hears.recv_timeout(QUIET).is_err(), "a hung round spoke");
        drop(held);
        assert_eq!(hears.recv_timeout(PATIENCE)?, ALIVE);
        stop.store(true, Ordering::Relaxed);
        frees.send(())?;
        Ok(())
    })?;
    fs::remove_dir_all(dir)?;
    Ok(())
}
