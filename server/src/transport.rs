use crate::panel;
use crate::players::Participant;
use craftverse_engine::localization::Messages;
use sha2::{Digest, Sha256};
use std::{net::Ipv4Addr, sync::Arc, time::Duration};
use tokio::{sync::Semaphore, time::timeout};
use wtransport::{
    Connection, Endpoint, Identity, RecvStream, SendStream, ServerConfig, endpoint::IncomingSession,
};

const DEADLINE: Duration = Duration::from_secs(12);

// Only the operator may opt into sharing one world between different local sites.
// Reject the whole list on a typo. Never trust an Origin supplied by the client itself.
fn local_origins(input: &str) -> Option<Arc<[String]>> {
    input
        .split(',')
        .map(|entry| {
            let origin = entry.trim();
            let (scheme, authority) = origin.split_once("://")?;
            let (host, port) = authority.split_once(':')?;
            let number = port.parse::<u16>().ok()?;
            if !matches!(host, "127.0.0.1" | "localhost")
                || !matches!(scheme, "http" | "https")
                || number == 0
                || port != number.to_string()
            {
                return None;
            }
            // Browsers omit the default port in the Origin header.
            Some(match (scheme, number) {
                ("http", 80) | ("https", 443) => format!("{scheme}://{host}"),
                _ => origin.to_owned(),
            })
        })
        .collect()
}

pub fn run(
    messages: &Messages,
    library: panel::Library,
    seed: u64,
    port: u16,
) -> Result<(), String> {
    let origin = std::env::var("CV_ORIGIN").unwrap_or_else(|_| "http://localhost:5173".into());
    let origins = local_origins(&origin).ok_or(messages.text("origin"))?;
    let bind = match std::env::var("CV_BIND").as_deref() {
        Err(_) | Ok("127.0.0.1") => Ipv4Addr::LOCALHOST,
        Ok("0.0.0.0") => Ipv4Addr::UNSPECIFIED,
        _ => return Err(messages.text("listen").into()),
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| messages.text("listen"))?;
    runtime.block_on(async {
        let identity = Identity::self_signed(["127.0.0.1"]).map_err(|_| messages.text("listen"))?;
        let hash = identity.certificate_chain().as_slice()[0].hash();
        let pin = hash
            .as_ref()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        let config = ServerConfig::builder()
            .with_bind_address((bind, port).into())
            .with_identity(identity)
            .keep_alive_interval(Some(Duration::from_secs(3)))
            .build();
        let endpoint = Endpoint::server(config).map_err(|_| messages.text("listen"))?;
        let addr = endpoint.local_addr().map_err(|_| messages.text("listen"))?;
        let address = format!("https://127.0.0.1:{}/play#{pin}", addr.port());
        let (panel, initial) =
            panel::start(messages, library, seed, *hash.as_ref(), address.clone()).await?;
        println!("{} {address}", messages.text("listening"));
        println!("{}", messages.with_value("allowed", &origins.join(", ")));

        panel::announce(messages, &panel, initial);
        let shutdown = crate::panel::shutdown_signal();
        tokio::pin!(shutdown);
        let slots = Arc::new(Semaphore::new(16));
        loop {
            let incoming = tokio::select! {
                incoming = endpoint.accept() => incoming,
                () = &mut shutdown => return panel.shutdown().map_err(|_| messages.text("world").to_owned()),
            };
            let Ok(slot) = slots.clone().try_acquire_owned() else {
                incoming.refuse();
                continue;
            };
            let allowed = origins.clone();
            let panel = panel.clone();
            tokio::spawn(async move {
                let _slot = slot;
                if let Some(member) = handshake(incoming, &allowed, &panel).await {
                    member.follow().await;
                }
            });
        }
    })
}

struct Link {
    connection: Connection,
    tx: SendStream,
    rx: RecvStream,
    offered: [u8; 66],
}

async fn open(incoming: IncomingSession, origins: &[String]) -> Option<Link> {
    let request = incoming.await.ok()?;
    if !request
        .origin()
        .is_some_and(|v| origins.iter().any(|o| o == v))
        || request.path() != "/play"
    {
        request.forbidden().await;
        return None;
    }
    let connection = request.accept().await.ok()?;
    if connection.max_datagram_size()? < 4 {
        return None;
    }
    let (mut tx, mut rx) = connection.accept_bi().await.ok()?;
    let mut hello = [0; 4];
    rx.read_exact(&mut hello).await.ok()?;
    if &hello != b"CVWT" {
        return None;
    }
    tx.write_all(b"CVOK").await.ok()?;
    let packet = connection.receive_datagram().await.ok()?;
    if &packet[..] != b"PING" {
        return None;
    }
    connection.send_datagram(b"PONG").ok()?;
    let mut offered = [0; 66];
    rx.read_exact(&mut offered).await.ok()?;
    Some(Link {
        connection,
        tx,
        rx,
        offered,
    })
}

// The same 16 permits cover handshakes, idle guests and active players. Only
// the idle phase can remain open without completing a signed admission.
async fn handshake(
    incoming: IncomingSession,
    origins: &[String],
    panel: &panel::Panel,
) -> Option<Participant> {
    let mut link = timeout(DEADLINE, open(incoming, origins)).await.ok()??;
    let mut changes = panel.subscribe();
    let mut waiting = false;
    let admission = loop {
        if let Some(world) = panel.current() {
            break world;
        }
        if !waiting {
            let mut reply = [0; 4];
            timeout(DEADLINE, async {
                link.tx.write_all(b"WAIT").await.ok()?;
                link.rx.read_exact(&mut reply).await.ok()
            })
            .await
            .ok()??;
            if &reply != b"HOLD" {
                return None;
            }
            waiting = true;
            continue;
        }
        tokio::select! {
            _ = link.connection.closed() => return None,
            changed = changes.changed() => changed.ok()?,
        }
    };
    timeout(DEADLINE, admit(link, admission)).await.ok()?
}

// The browser resolves all three kinds locally. Only the ordered identities
// cross the wire, never package files, private paths or client preferences.
fn receipt(plan: &serde_json::Value) -> Option<[u8; 32]> {
    let mut hash = Sha256::new();
    for required in plan["packages"].as_array()? {
        hash.update(required["digest"].as_str()?.as_bytes());
    }
    Some(hash.finalize().into())
}

async fn admit(mut link: Link, admission: panel::Admission) -> Option<Participant> {
    let panel::Admission {
        players,
        catalog,
        plan,
        changed,
    } = admission;
    let initial = compare(&catalog, &link.offered);
    if initial == b"VERS" {
        link.tx.write_all(initial).await.ok()?;
        let _ = link.tx.finish().await;
        return None;
    }
    // A matching gameplay catalog alone cannot bypass resource or shader checks.
    let body = serde_json::to_vec(&plan).ok()?;
    if body.len() > panel::MAX_PLAN_BYTES {
        return None;
    }
    link.tx.write_all(b"PLAN").await.ok()?;
    link.tx.write_all(initial).await.ok()?;
    link.tx
        .write_all(&(body.len() as u32).to_be_bytes())
        .await
        .ok()?;
    link.tx.write_all(&body).await.ok()?;
    let mut hello = [0; 4];
    link.rx.read_exact(&mut hello).await.ok()?;
    if &hello != b"SYNC" {
        return None;
    }
    link.rx.read_exact(&mut link.offered).await.ok()?;
    let mut installed = [0; 32];
    link.rx.read_exact(&mut installed).await.ok()?;
    let response = if changed.has_changed().ok()? {
        b"NEXT"
    } else if installed != receipt(&plan)? {
        b"PACK"
    } else {
        compare(&catalog, &link.offered)
    };
    link.tx.write_all(response).await.ok()?;
    link.rx.read_exact(&mut hello).await.ok()?;
    if matches!(&hello, b"JOIN" | b"TAKE") && response == b"PASS" {
        return players
            .join(
                link.connection,
                link.tx,
                link.rx,
                link.offered,
                &hello == b"TAKE",
                changed,
            )
            .await;
    }
    if &hello == b"DONE" {
        let _ = link.tx.finish().await;
    }
    None
}

fn compare(expected: &[u8; 66], offered: &[u8; 66]) -> &'static [u8; 4] {
    if offered[..2] != expected[..2] {
        b"VERS"
    } else if offered[2..34] != expected[2..34] {
        b"PACK"
    } else if offered[34..] != expected[34..] {
        b"MAPS"
    } else {
        b"PASS"
    }
}

#[test]
fn explicit_local_origins_only() {
    let entries = local_origins("https://127.0.0.1:4001, http://localhost:4002").unwrap();
    assert_eq!(
        &*entries,
        ["https://127.0.0.1:4001", "http://localhost:4002"]
    );
    assert_eq!(
        local_origins("https://localhost:443").unwrap()[0],
        "https://localhost"
    );
    for bad in [
        "",
        "*",
        "null",
        "https://localhost",
        "https://localhost:0",
        "https://localhost:443/",
        "https://localhost:04001",
        "http://localhost:65536",
        "https://localhost.attacker.invalid:4001",
        "http://0.0.0.0:4001",
        "https://localhost:4001,",
        "https://localhost:4001,https://example.com:4002",
    ] {
        assert!(local_origins(bad).is_none(), "{bad}");
    }
}

#[test]
fn rejects_mismatches() {
    let catalog = [1; 66];
    for (offset, reason) in [
        (1, b"VERS"),
        (2, b"PACK"),
        (33, b"PACK"),
        (34, b"MAPS"),
        (65, b"MAPS"),
    ] {
        let mut offered = catalog;
        offered[offset] ^= 1;
        assert_eq!(compare(&catalog, &offered), reason);
    }
}
