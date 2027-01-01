use crate::panel;
use crate::players::{Participant, Players};
use craftverse_engine::localization::Messages;
use std::{net::Ipv4Addr, sync::Arc, time::Duration};
use tokio::{sync::Semaphore, time::timeout};
use wtransport::{Endpoint, Identity, ServerConfig, endpoint::IncomingSession};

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
        let instance = panel.instance();
        println!(
            "{} {address}",
            messages.with_value(
                if std::env::var_os("CV_WORLD_DIR").is_some() {
                    "persistent"
                } else {
                    "ready"
                },
                &instance
            )
        );
        println!("{}", messages.with_value("allowed", &origins.join(", ")));

        panel::announce(messages, &panel, initial);
        panel.current().0.start();
        let slots = Arc::new(Semaphore::new(16));
        loop {
            let incoming = endpoint.accept().await;
            let Ok(slot) = slots.clone().try_acquire_owned() else {
                incoming.refuse();
                continue;
            };
            let allowed = origins.clone();
            let (peers, catalog) = panel.current();
            tokio::spawn(async move {
                let _slot = slot;
                if let Ok(Some(member)) =
                    timeout(DEADLINE, handshake(incoming, &allowed, catalog, peers)).await
                {
                    member.follow().await;
                }
            });
        }
    })
}

async fn handshake(
    incoming: IncomingSession,
    origins: &[String],
    catalog: [u8; 66],
    players: Arc<Players>,
) -> Option<Participant> {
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
    let response = compare(&catalog, &offered);
    tx.write_all(response).await.ok()?;
    // Keep the connection alive until the browser confirms receipt.
    rx.read_exact(&mut hello).await.ok()?;
    if matches!(&hello, b"JOIN" | b"TAKE") && response == b"PASS" {
        return players
            .join(connection, tx, rx, offered, &hello == b"TAKE")
            .await;
    }
    if &hello == b"DONE" {
        let _ = tx.finish().await;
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
