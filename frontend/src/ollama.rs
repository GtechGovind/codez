//! Asks Ollama, the local model server, which models it has.

use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    time::Duration,
};

use anyhow::{Context, Result};
use serde_json::Value;

pub const ADDRESS: &str = "localhost:11434";
/// Windows tries for two seconds if nothing listens there. A local server answers at once.
const CONNECT_TIMEOUT: Duration = Duration::from_millis(300);
const TIMEOUT: Duration = Duration::from_secs(2);

/// The names of the installed models. An error means that Ollama is not running.
pub fn installed_models() -> Result<Vec<String>> {
    let address = SocketAddr::from(([127, 0, 0, 1], 11434));
    let mut connection = TcpStream::connect_timeout(&address, CONNECT_TIMEOUT)?;
    connection.set_read_timeout(Some(TIMEOUT))?;
    // HTTP 1.0, so that the answer ends when the connection closes.
    write!(connection, "GET /api/tags HTTP/1.0\r\nHost: {ADDRESS}\r\n\r\n")?;
    let mut answer = String::new();
    connection.read_to_string(&mut answer)?;

    let (_, body) = answer.split_once("\r\n\r\n").context("not an HTTP answer")?;
    let body: Value = serde_json::from_str(body)?;
    let models = body["models"].as_array().context("no list of models")?;
    Ok(models.iter().filter_map(|model| Some(model["name"].as_str()?.to_owned())).collect())
}
