//! How a device finds the computer at home: it calls into the network, and only
//! the computer it knows, or one that is waiting for a new device, answers in a
//! way it understands. Strangers learn nothing but that somebody is there.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

use sha2::{Digest, Sha256};
use tokio::net::UdpSocket;
use tokio::time::Instant;

use crate::keys::PublicKey;
use crate::{LinkError, PORT};

const CALL: &[u8; 6] = b"NDGL?\x01";
const REPLY: &[u8; 6] = b"NDGL!\x01";
const NONCE: usize = 16;
/// Longer than the answer, so that nobody can use the computer to flood others.
const CALL_LENGTH: usize = 40;
/// `[reply][is pairing][port][who]`
const REPLY_LENGTH: usize = 6 + 1 + 2 + 16;
/// The call may get lost, so it is repeated.
const AGAIN: Duration = Duration::from_millis(400);

/// Whom a device looks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wanted {
    /// Whoever waits for a new device.
    Pairing,
    /// The computer it knows.
    Known(PublicKey),
}

/// Everybody in this network.
#[must_use]
pub const fn everybody() -> SocketAddr {
    SocketAddr::new(IpAddr::V4(Ipv4Addr::BROADCAST), PORT)
}

/// Somebody at home, not from the internet: only those are let in.
#[must_use]
pub fn is_at_home(address: IpAddr) -> bool {
    match address.to_canonical() {
        IpAddr::V4(ip) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
        IpAddr::V6(ip) => ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local(),
    }
}

/// Only who knows the key can tell that this belongs to it.
fn proof(key: &PublicKey, nonce: &[u8]) -> [u8; 16] {
    let mut hash = Sha256::new();
    hash.update(b"nudgeling here 1");
    hash.update(key.0);
    hash.update(nonce);
    let all: [u8; 32] = hash.finalize().into();
    let mut half = [0; 16];
    half.copy_from_slice(&all[..16]);
    half
}

/// What the computer answers to `call`, if it is one. `port`: where it listens.
#[must_use]
pub fn reply_to(call: &[u8], key: &PublicKey, port: u16, is_pairing: bool) -> Option<Vec<u8>> {
    let nonce = call.strip_prefix(CALL)?.get(..NONCE)?;
    if call.len() != CALL_LENGTH {
        return None;
    }
    let mut reply = REPLY.to_vec();
    reply.push(u8::from(is_pairing));
    reply.extend_from_slice(&port.to_be_bytes());
    reply.extend_from_slice(&proof(key, nonce));
    Some(reply)
}

/// The port of the one that answered, if it is `wanted`.
fn understand(reply: &[u8], nonce: &[u8], wanted: Wanted) -> Option<u16> {
    let rest = reply.strip_prefix(REPLY)?;
    if reply.len() != REPLY_LENGTH {
        return None;
    }
    let is_it = match wanted {
        Wanted::Pairing => rest[0] == 1,
        Wanted::Known(key) => rest[3..] == proof(&key, nonce),
    };
    is_it.then(|| u16::from_be_bytes([rest[1], rest[2]]))
}

/// Calls `whom` (see [`everybody`]) until the wanted one answers.
///
/// # Errors
/// There is no network, or nobody answers in time.
pub async fn find(
    wanted: Wanted,
    whom: SocketAddr,
    patience: Duration,
) -> Result<SocketAddr, LinkError> {
    // On the same computer nothing has to be open to the outside.
    let from = if whom.ip().is_loopback() {
        Ipv4Addr::LOCALHOST
    } else {
        Ipv4Addr::UNSPECIFIED
    };
    let socket = UdpSocket::bind((from, 0)).await?;
    socket.set_broadcast(true)?;
    let mut call = [0; CALL_LENGTH];
    call[..CALL.len()].copy_from_slice(CALL);
    let nonce = CALL.len()..CALL.len() + NONCE;
    getrandom::fill(&mut call[nonce.clone()])
        .map_err(|err| std::io::Error::other(err.to_string()))?;
    let end = Instant::now() + patience;
    let mut again = tokio::time::interval(AGAIN);
    let mut buffer = [0; 64];
    loop {
        tokio::select! {
            () = tokio::time::sleep_until(end) => return Err(LinkError::TimedOut),
            _ = again.tick() => {
                socket.send_to(&call, whom).await?;
            }
            heard = socket.recv_from(&mut buffer) => {
                // Windows reports here that nobody listens at some address.
                let Ok((length, from)) = heard else { continue };
                let port = understand(&buffer[..length], &call[nonce.clone()], wanted);
                if let Some(port) = port.filter(|_| is_at_home(from.ip())) {
                    return Ok(SocketAddr::new(from.ip(), port));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Keys;

    #[tokio::test]
    async fn only_the_wanted_one_is_found() {
        let key = Keys::generate().expect("keys").public();
        let other = Keys::generate().expect("keys").public();
        let socket = UdpSocket::bind("127.0.0.1:0").await.expect("bind");
        let address = socket.local_addr().expect("address");
        tokio::spawn(async move {
            let mut buffer = [0; 100];
            while let Ok((length, from)) = socket.recv_from(&mut buffer).await {
                let reply = reply_to(&buffer[..length], &key, 4711, false).expect("a call");
                assert!(reply.len() <= length);
                socket.send_to(&reply, from).await.expect("send");
            }
        });
        let look = |wanted| find(wanted, address, Duration::from_millis(600));
        let found = look(Wanted::Known(key)).await.expect("found");
        assert_eq!(found, SocketAddr::from(([127, 0, 0, 1], 4711)));
        assert!(look(Wanted::Known(other)).await.is_err());
        assert!(look(Wanted::Pairing).await.is_err(), "none is open");
    }

    #[test]
    fn answers_nothing_else() {
        let key = Keys::generate().expect("keys").public();
        assert!(reply_to(b"", &key, 1, true).is_none());
        assert!(reply_to(b"NDGL?\x01 too short", &key, 1, true).is_none());
        assert!(reply_to(&[0; CALL_LENGTH], &key, 1, true).is_none());
    }

    #[test]
    fn home_is_not_the_internet() {
        let is_home = |ip: &str| is_at_home(ip.parse().expect(ip));
        for ip in [
            "127.0.0.1",
            "192.168.1.4",
            "10.0.2.2",
            "172.20.0.1",
            "fe80::1",
            "fd00::1",
        ] {
            assert!(is_home(ip), "{ip}");
        }
        for ip in [
            "8.8.8.8",
            "172.40.0.1",
            "2001:4860:4860::8888",
            "::ffff:8.8.8.8",
        ] {
            assert!(!is_home(ip), "{ip}");
        }
        assert!(is_home("::ffff:192.168.1.4"));
    }
}
