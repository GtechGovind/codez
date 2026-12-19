//! Asks Ollama, the local model server, which models it has.

use std::{
    io::{Read, Write},
    net::{IpAddr, Ipv6Addr, SocketAddr, TcpStream, ToSocketAddrs},
    time::Duration,
};

use anyhow::{Context, Result};
use serde_json::Value;

pub const ADDRESS: &str = "localhost:11434";
/// Windows tries for two seconds if nothing listens there. A local server answers at once.
const CONNECT_TIMEOUT: Duration = Duration::from_millis(300);
/// Another computer may be further away.
const REMOTE_CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
const TIMEOUT: Duration = Duration::from_secs(2);

/// The names of the installed models, and where Ollama answered. An error means that Ollama is not running.
///
/// `endpoint` is where the agent reaches Ollama, if it is not on this computer. `OLLAMA_HOST` is asked too,
/// and then the usual address.
pub fn installed_models(endpoint: Option<&str>) -> Result<(String, Vec<String>)> {
    let from_variable = std::env::var("OLLAMA_HOST").ok();
    let places = [endpoint, from_variable.as_deref()].into_iter().flatten().filter_map(socket_address);
    let mut last_error = None;
    for address in places.chain([SocketAddr::from(([127, 0, 0, 1], 11434))]) {
        match models_at(address) {
            // The usual place keeps its usual name.
            Ok(models) if address.port() == 11434 && is_local(&address) => {
                return Ok((ADDRESS.into(), models));
            }
            Ok(models) => return Ok((address.to_string(), models)),
            Err(error) => last_error = Some(error),
        }
    }
    Err(last_error.expect("the usual address is always tried"))
}

/// True for this computer.
fn is_local(address: &SocketAddr) -> bool {
    address.ip().is_loopback()
}

/// `http://box:11434/v1` or `box` -> the address of `box:11434`. A bare IPv6 address such as `::1` works too.
/// `0.0.0.0`, where Ollama listens on all addresses, is this computer: Windows cannot connect to it as it is.
pub fn socket_address(place: &str) -> Option<SocketAddr> {
    found_address(place).map(|address| match address.ip() {
        IpAddr::V4(ip) if ip.is_unspecified() => SocketAddr::from(([127, 0, 0, 1], address.port())),
        IpAddr::V6(ip) if ip.is_unspecified() => SocketAddr::from((Ipv6Addr::LOCALHOST, address.port())),
        _ => address,
    })
}

fn found_address(place: &str) -> Option<SocketAddr> {
    let place = place.trim();
    let place = place.split_once("://").map_or(place, |(_, rest)| rest);
    let host = place.split('/').next()?.trim();
    if host.is_empty() {
        return None;
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        return Some(SocketAddr::new(ip, 11434));
    }
    let has_port =
        host.rsplit_once(':').is_some_and(|(_, port)| port.parse::<u16>().is_ok()) && !host.ends_with(']');
    let host = if has_port { host.to_owned() } else { format!("{host}:11434") };
    host.to_socket_addrs().ok()?.next()
}

fn models_at(address: SocketAddr) -> Result<Vec<String>> {
    let timeout = if is_local(&address) { CONNECT_TIMEOUT } else { REMOTE_CONNECT_TIMEOUT };
    let mut connection = TcpStream::connect_timeout(&address, timeout)?;
    connection.set_read_timeout(Some(TIMEOUT))?;
    // HTTP 1.0, so that the answer ends when the connection closes.
    write!(connection, "GET /api/tags HTTP/1.0\r\nHost: {address}\r\n\r\n")?;
    let mut answer = String::new();
    connection.read_to_string(&mut answer)?;

    let (_, body) = answer.split_once("\r\n\r\n").context("not an HTTP answer")?;
    let body: Value = serde_json::from_str(body)?;
    let models = body["models"].as_array().context("no list of models")?;
    Ok(models.iter().filter_map(|model| Some(model["name"].as_str()?.to_owned())).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_endpoint_gives_the_address_of_ollama() {
        let address = |place| socket_address(place).map(|address| address.to_string());
        assert_eq!(address("http://127.0.0.1:11434/v1").as_deref(), Some("127.0.0.1:11434"));
        assert_eq!(address("10.0.0.5").as_deref(), Some("10.0.0.5:11434"));
        assert_eq!(address("http://10.0.0.5:9000").as_deref(), Some("10.0.0.5:9000"));
        assert_eq!(address("http://[::1]:11434/").as_deref(), Some("[::1]:11434"));
        assert_eq!(address("::1").as_deref(), Some("[::1]:11434"));
        assert_eq!(address("0.0.0.0").as_deref(), Some("127.0.0.1:11434"));
        assert_eq!(address("http://[::]:9000").as_deref(), Some("[::1]:9000"));
        assert_eq!(address("http://"), None);
    }
}
