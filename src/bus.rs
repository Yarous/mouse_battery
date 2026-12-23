use std::{io, time::Duration};

use async_io::{Timer, block_on};
use futures_lite::FutureExt;
use zbus::{
    blocking::{Connection, Proxy},
    connection::Builder,
    proxy::CacheProperties,
};

const TIMEOUT: Duration = Duration::from_secs(1);

pub fn wait<T>(timeout: Duration, request: impl Future<Output = T>) -> io::Result<T> {
    block_on(async { Ok(request.await) }.or(async {
        Timer::after(timeout).await;
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "D-Bus request timed out",
        ))
    }))
}

// zbus's method_timeout covers regular calls, but not the initial handshake
// or call_with_flags. Apply the same deadline explicitly to both.
pub fn request<T>(operation: impl Future<Output = zbus::Result<T>>) -> zbus::Result<T> {
    wait(TIMEOUT, operation)?
}

fn connect(builder: Builder<'_>) -> zbus::Result<Connection> {
    request(builder.method_timeout(TIMEOUT).build()).map(Connection::from)
}

pub fn system() -> zbus::Result<Connection> {
    connect(Builder::system()?)
}

pub fn session() -> zbus::Result<Connection> {
    connect(Builder::session()?)
}

pub fn proxy<'a>(
    bus: &Connection,
    name: &'a str,
    path: &'a str,
    interface: &'a str,
) -> Option<Proxy<'a>> {
    zbus::blocking::proxy::Builder::new(bus)
        .destination(name)
        .ok()?
        .path(path)
        .ok()?
        .interface(interface)
        .ok()?
        .cache_properties(CacheProperties::No)
        .build()
        .ok()
}
