use crate::lan::Lan;
use std::net::{IpAddr, Ipv4Addr};
use tokio::{net::UdpSocket, runtime::Runtime};

const DISCOVERY_PORT: u16 = 40771;
const PREFIX: &str = "LMS/1 DISCOVER ";

fn answer(query: &[u8], port: u16) -> Option<String> {
    let nonce = std::str::from_utf8(query).ok()?.strip_prefix(PREFIX)?;
    if nonce.len() != 32 || !nonce.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some(format!("LMS/1 {nonce} {port}"))
}

// Broadcast reception needs a wildcard bind. Answer only clients of the
// selected LAN. A busy UDP port must not prevent HTTP or manual setup.
pub fn listen(rt: &Runtime, lan: Lan, port: u16) {
    if lan.ip.is_loopback() {
        return;
    }
    let bind = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, DISCOVERY_PORT));
    let Ok(socket) = rt.block_on(bind) else {
        return;
    };
    rt.spawn(async move {
        let mut buf = [0; 64];
        loop {
            let (len, peer) = match socket.recv_from(&mut buf).await {
                Ok(pair) => pair,
                Err(_) => {
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                    continue;
                }
            };
            if let IpAddr::V4(ip) = peer.ip()
                && ip.is_private()
                && lan.allows(ip)
                && let Some(reply) = answer(&buf[..len], port)
            {
                let _ = socket.send_to(reply.as_bytes(), peer).await;
            }
        }
    });
}

#[test]
fn discovery_protocol() {
    let token = "0123456789abcdef0123456789abcdef";
    assert_eq!(
        answer(format!("{PREFIX}{token}").as_bytes(), 8181),
        Some(format!("LMS/1 {token} 8181"))
    );
    for malformed in [
        "",
        "LMS/1 DISCOVER 0",
        &format!("{PREFIX}{token}!"),
        &format!("LMS/2 DISCOVER {token}"),
        &format!("{PREFIX}{}", "z".repeat(32)),
    ] {
        assert!(answer(malformed.as_bytes(), 8181).is_none());
    }
}
