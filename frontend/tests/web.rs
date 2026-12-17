//! Story F4: pictures from the web.

use std::{
    io::{Read, Write},
    net::TcpListener,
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
    let client = web::client(tokio.handle().clone()).unwrap();
    // Not on tokio, because GPUI does not run there.
    let answer = futures::executor::block_on(client.get(&address, AsyncBody(Inner::Empty), true)).unwrap();
    assert!(answer.status().is_success());
    let mut body = String::new();
    futures::executor::block_on(answer.into_body().read_to_string(&mut body)).unwrap();
    assert_eq!(body, "picture");
}
