use std::io;
#[cfg(target_os = "linux")]
use std::os::linux::net::SocketAddrExt;
#[cfg(target_os = "linux")]
use std::os::unix::net::{SocketAddr, UnixDatagram};

pub const SOCKET_VAR: &str = "NOTIFY_SOCKET";
pub const READY: &str = "READY=1";
pub const ALIVE: &str = "WATCHDOG=1";
#[cfg(target_os = "linux")]
const ABSTRACT: char = '@';

#[cfg(not(target_os = "linux"))]
pub fn notify(_: &str, _: &str) -> io::Result<()> {
    Err(io::Error::from(io::ErrorKind::Unsupported))
}

#[cfg(target_os = "linux")]
pub fn notify(socket: &str, state: &str) -> io::Result<()> {
    let sender = UnixDatagram::unbound()?;
    let address = match socket.strip_prefix(ABSTRACT) {
        Some(name) => SocketAddr::from_abstract_name(name.as_bytes())?,
        None => SocketAddr::from_pathname(socket)?,
    };
    sender.send_to_addr(state.as_bytes(), &address)?;
    Ok(())
}

#[cfg(test)]
#[path = "../tests/process.test.rs"]
mod tests;
