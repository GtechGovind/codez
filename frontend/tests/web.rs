//! Story F4: pictures from the web.

use std::{
    io::{Read, Write},
    net::{IpAddr, TcpListener},
    thread,
};

use codez_app::web;
use futures::AsyncReadExt;
use gpui_kit::http_client::{AsyncBody, Inner};
use tokio::runtime::Runtime;

#[test]
fn a_picture_comes_from_the_web() {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/a.png", server.local_addr().unwrap());
    thread::spawn(move || {
        let (mut connection, _) = server.accept().unwrap();
        let _ = connection.read(&mut [0; 1024]).unwrap();
        connection.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 7\r\n\r\npicture").unwrap();
    });

    let tokio = Runtime::new().unwrap();
    let client = web::local_client(tokio.handle().clone()).unwrap();
    // Not on tokio, because GPUI does not run there.
    let answer = futures::executor::block_on(client.get(&address, AsyncBody(Inner::Empty), true)).unwrap();
    assert!(answer.status().is_success());
    let mut body = String::new();
    futures::executor::block_on(answer.into_body().read_to_string(&mut body)).unwrap();
    assert_eq!(body, "picture");
}

#[test]
fn a_picture_never_comes_from_this_computer_or_the_local_network() {
    let tokio = Runtime::new().unwrap();
    let client = web::client(tokio.handle().clone()).unwrap();
    for address in ["http://127.0.0.1:9/a.png", "http://[::1]:9/a.png", "http://localhost:9/a.png"] {
        let answer = futures::executor::block_on(client.get(address, AsyncBody(Inner::Empty), true));
        assert!(answer.is_err(), "{address} is refused");
    }
}

#[test]
fn only_public_addresses_count_as_public() {
    let public = |address: &str| web::is_public(address.parse::<IpAddr>().unwrap());
    for local in
        ["127.0.0.1", "10.1.2.3", "192.168.1.1", "172.16.0.1", "169.254.1.1", "100.64.0.1", "0.0.0.0"]
    {
        assert!(!public(local), "{local}");
    }
    for local in ["198.18.0.1", "240.0.0.1", "255.255.255.255"] {
        assert!(!public(local), "reserved: {local}");
    }
    for local in ["::1", "::", "fd00::1", "fe80::1", "::ffff:192.168.1.1", "::127.0.0.1", "64:ff9b::7f00:1"] {
        assert!(!public(local), "{local}");
    }
    assert!(public("93.184.216.34"));
    assert!(public("2606:2800:220:1::1"));
    assert!(public("64:ff9b::5db8:d822"), "NAT64 of a public address");
}
