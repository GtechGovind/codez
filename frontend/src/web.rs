//! Loads pictures from the web. GPUI asks for them, but brings no client of its own.
//!
//! A picture in a reply must not reach this computer or the local network, such as a router's page. The
//! address of each request, of each redirect, and of each name the client looks up is checked for that.

use std::{
    net::{IpAddr, SocketAddr, ToSocketAddrs},
    sync::Arc,
    time::Duration,
};

use anyhow::{bail, ensure};
use futures::{FutureExt, future::BoxFuture};
use gpui_kit::http_client::{AsyncBody, HttpClient, Request, Response, Url, http::HeaderValue};
use reqwest::{
    dns::{Addrs, Name, Resolve, Resolving},
    redirect::{Attempt, Policy},
};
use tokio::runtime::Handle;

/// GPUI takes no larger picture either.
const LARGEST: usize = 32 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(30);
const REDIRECTS: usize = 10;
const LOCAL: &str = "the address is on this computer or the local network";

struct WebClient {
    client: reqwest::Client,
    tokio: Handle,
    allows_local: bool,
}

/// Reaches public addresses only.
pub fn client(tokio: Handle) -> anyhow::Result<Arc<dyn HttpClient>> {
    let client = reqwest::Client::builder()
        .user_agent("codez")
        .timeout(TIMEOUT)
        .dns_resolver(PublicOnly)
        .redirect(Policy::custom(follow_if_public))
        .build()?;
    Ok(Arc::new(WebClient { client, tokio, allows_local: false }))
}

/// For tests: also reaches this computer, where their server is.
pub fn local_client(tokio: Handle) -> anyhow::Result<Arc<dyn HttpClient>> {
    let client = reqwest::Client::builder().user_agent("codez").timeout(TIMEOUT).build()?;
    Ok(Arc::new(WebClient { client, tokio, allows_local: true }))
}

/// Whether an address can be on the public internet. False for this computer, the local network, and
/// addresses that are reserved.
pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let [first, second, ..] = ip.octets();
            // 0.0.0.0/8 is this network, 100.64.0.0/10 is shared by a provider's customers, 198.18.0.0/15
            // is for tests of networks, and 240.0.0.0/4 is reserved.
            let is_reserved = first == 0
                || (first == 100 && second & 0xC0 == 64)
                || (first == 198 && second & 0xFE == 18)
                || first >= 240;
            !(ip.is_loopback()
                || ip.is_private()
                || ip.is_link_local()
                || ip.is_broadcast()
                || ip.is_documentation()
                || ip.is_multicast()
                || is_reserved)
        }
        // An IPv4 address in an IPv6 one counts as itself: mapped (::ffff:a.b.c.d), the old compatible form
        // (::a.b.c.d), and NAT64 (64:ff9b::a.b.c.d), which a gateway turns into the IPv4 address.
        IpAddr::V6(ip) => match ip.to_ipv4().or_else(|| nat64(ip)) {
            Some(ip) => is_public(ip.into()),
            None => {
                !(ip.is_loopback()
                    || ip.is_unspecified()
                    || ip.is_unique_local()
                    || ip.is_unicast_link_local()
                    || ip.is_multicast())
            }
        },
    }
}

/// The IPv4 address that a NAT64 address of the well-known prefix stands for.
fn nat64(ip: std::net::Ipv6Addr) -> Option<std::net::Ipv4Addr> {
    let octets = ip.octets();
    let is_nat64 = octets[..12] == [0x00, 0x64, 0xff, 0x9b, 0, 0, 0, 0, 0, 0, 0, 0];
    is_nat64.then(|| std::net::Ipv4Addr::new(octets[12], octets[13], octets[14], octets[15]))
}

/// A web address whose host is not a local IP address. A name is checked when it is looked up.
fn is_allowed(url: &reqwest::Url) -> bool {
    let Some(host) = url.host_str() else { return false };
    let host = host.trim_start_matches('[').trim_end_matches(']');
    matches!(url.scheme(), "http" | "https") && host.parse::<IpAddr>().ok().is_none_or(is_public)
}

fn follow_if_public(attempt: Attempt) -> reqwest::redirect::Action {
    if attempt.previous().len() >= REDIRECTS {
        return attempt.error("too many redirects");
    }
    match is_allowed(attempt.url()) {
        true => attempt.follow(),
        false => attempt.error(LOCAL),
    }
}

/// Looks up names as the system does, and keeps only the public addresses.
struct PublicOnly;

impl Resolve for PublicOnly {
    fn resolve(&self, name: Name) -> Resolving {
        let host = name.as_str().to_owned();
        Box::pin(async move {
            let found = tokio::task::spawn_blocking(move || {
                (host.as_str(), 0).to_socket_addrs().map(Iterator::collect::<Vec<SocketAddr>>)
            });
            let public: Vec<SocketAddr> =
                found.await??.into_iter().filter(|address| is_public(address.ip())).collect();
            if public.is_empty() {
                return Err(LOCAL.into());
            }
            Ok(Box::new(public.into_iter()) as Addrs)
        })
    }
}

impl HttpClient for WebClient {
    fn user_agent(&self) -> Option<&HeaderValue> {
        None
    }

    fn proxy(&self) -> Option<&Url> {
        None
    }

    /// Only the address is used, because a picture needs no more.
    fn send(&self, request: Request<AsyncBody>) -> BoxFuture<'static, anyhow::Result<Response<AsyncBody>>> {
        let address = request.uri().to_string();
        let request = self.client.get(&address);
        let allows_local = self.allows_local;
        let answer = self.tokio.spawn(async move {
            if !allows_local && !reqwest::Url::parse(&address).is_ok_and(|url| is_allowed(&url)) {
                bail!(LOCAL);
            }
            let mut answer = request.send().await?;
            let status = answer.status();
            let mut body = Vec::new();
            while let Some(part) = answer.chunk().await? {
                body.extend_from_slice(&part);
                ensure!(body.len() <= LARGEST, "the picture is too large");
            }
            Ok(Response::builder().status(status).body(body.into())?)
        });
        // GPUI drops the future when the picture is no longer needed. Dropping a tokio task does not stop
        // it, so the guard aborts it: otherwise it would download on for up to 30 s.
        let guard = AbortOnDrop(answer.abort_handle());
        async move {
            let answer = answer.await?;
            drop(guard);
            answer
        }
        .boxed()
    }
}

struct AbortOnDrop(tokio::task::AbortHandle);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}
