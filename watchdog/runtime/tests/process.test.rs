use std::fs;
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixDatagram};
use std::process;

use super::{READY, notify};

fn received(socket: &UnixDatagram) -> String {
    let mut buffer = [0_u8; 64];
    let length = socket
        .recv(&mut buffer)
        .unwrap_or_else(|error| panic!("{error}"));
    String::from_utf8_lossy(&buffer[..length]).into_owned()
}

#[test]
fn the_notice_reaches_a_socket_named_by_its_path() {
    let folder = std::env::temp_dir().join(format!("watchdog-notice-{}", process::id()));
    fs::create_dir_all(&folder).unwrap_or_else(|error| panic!("{error}"));
    let path = folder.join("notify");
    let socket = UnixDatagram::bind(&path).unwrap_or_else(|error| panic!("{error}"));
    let named = path.to_str().unwrap_or_else(|| panic!("no text path"));
    notify(named, READY).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(received(&socket), "READY=1");
    let _ = fs::remove_dir_all(&folder);
}

#[test]
fn the_notice_reaches_an_abstract_socket_named_after_an_at_sign() {
    let name = format!("watchdog-notice-{}", process::id());
    let address =
        SocketAddr::from_abstract_name(name.as_bytes()).unwrap_or_else(|error| panic!("{error}"));
    let socket = UnixDatagram::bind_addr(&address).unwrap_or_else(|error| panic!("{error}"));
    notify(&format!("@{name}"), READY).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(received(&socket), "READY=1");
}

#[test]
fn a_socket_no_one_listens_on_is_an_error() {
    let absent = std::env::temp_dir().join(format!("watchdog-absent-{}", process::id()));
    let named = absent.to_str().unwrap_or_else(|| panic!("no text path"));
    assert!(notify(named, READY).is_err());
}
