use crate::panel;
use crate::players::{Participant, Players};
use craftverse_engine::localization::Messages;
use std::{net::Ipv4Addr, sync::Arc, time::Duration};
use tokio::{sync::Semaphore, time::timeout};
use wtransport::{Endpoint, Identity, ServerConfig, endpoint::IncomingSession};

const DEADLINE: Duration = Duration::from_secs(12);

pub fn run(
    messages: &Messages,
    library: panel::Library,
    seed: u64,
    port: u16,
) -> Result<(), String> {
    let origin = std::env::var("CV_ORIGIN").unwrap_or_else(|_| "http://localhost:5173".into());
    let local = origin.split_once("://").is_some_and(|(scheme, host)| {
        matches!(scheme, "http" | "https")
            && host.split_once(':').is_some_and(|(ip, port)| {
                matches!(ip, "127.0.0.1" | "localhost") && port.parse::<u16>().is_ok_and(|n| n > 0)
            })
    });
    if !local {
        return Err(messages.text("origin").into());
    }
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
        println!("{}", messages.with_value("allowed", &origin));

        panel::announce(messages, &panel, initial);
        panel.current().0.start();
        let slots = Arc::new(Semaphore::new(16));
        loop {
            let incoming = endpoint.accept().await;
            let Ok(slot) = slots.clone().try_acquire_owned() else {
                incoming.refuse();
                continue;
            };
            let allowed = origin.clone();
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
    origin: &str,
    catalog: [u8; 66],
    players: Arc<Players>,
) -> Option<Participant> {
    let request = incoming.await.ok()?;
    if request.origin() != Some(origin) || request.path() != "/play" {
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
