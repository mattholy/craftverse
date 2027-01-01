//! One admission authority and one presence list per running world.
//! Never hold the authority lock while waiting for a browser.
use crate::members::{BUILD, CHAT, Directory, History, valid_text};
use crate::panel::Console;
use craftverse_engine::network::{Authority, Frame, Message, Pending, Scope, Session};
use craftverse_session::Play;
use serde_json::{Value, json};
use std::path::Path;
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::{sync::watch, time::timeout};
use wtransport::{Connection, RecvStream, SendStream};

type Roster = BTreeMap<u64, String>;
const SWITCH: u16 = 0xfffe;
const RECHECK: u16 = 0xfffd;

struct Active {
    session: Session,
    connection: Connection,
}

struct State {
    authority: Authority,
    directory: Directory,
    live: BTreeMap<String, Active>,
    history: History,
    stopped: bool,
    tps: u64,
}

pub struct Players {
    pub(crate) world: u64,
    pub(crate) store: Mutex<Option<crate::checkpoint::Store>>,
    pub(crate) play: Mutex<Play>,
    // Lock order: membership, then Play, then checkpoint. No guard crosses an await.
    state: Mutex<State>,
    chat: tokio::sync::broadcast::Sender<String>,
    roster: watch::Sender<Roster>,
    packages: watch::Sender<()>,
    console: Arc<Console>,
    start: Instant,
}

impl Players {
    pub fn from_store(
        play: Play,
        store: Option<crate::checkpoint::Store>,
        world: u64,
        host: [u8; 32],
        catalog: &[u8; 66],
        admin_dir: &Path,
        console: Arc<Console>,
    ) -> Option<Arc<Self>> {
        let default_build = std::env::var("CV_ROLE").as_deref() == Ok("builder");
        Some(Arc::new(Self {
            world,
            store: Mutex::new(store),
            play: Mutex::new(play),
            state: Mutex::new(State {
                directory: Directory::open(admin_dir, default_build)?,
                live: Default::default(),
                history: History::open(admin_dir)?,
                stopped: false,
                tps: 0,
                authority: Authority::new(
                    world,
                    0,
                    host,
                    catalog[2..34].try_into().ok()?,
                    catalog[34..].try_into().ok()?,
                ),
            }),
            chat: tokio::sync::broadcast::channel(32).0,
            roster: watch::channel(Roster::new()).0,
            packages: watch::channel(()).0,
            console,
            start: Instant::now(),
        }))
    }

    pub fn watch_packages(&self) -> watch::Receiver<()> {
        self.packages.subscribe()
    }
    pub fn refresh_packages(&self) {
        self.packages.send_replace(());
    }

    fn save(&self, p: &mut Play) -> Option<()> {
        if let Some(store) = self.store.lock().ok()?.as_mut() {
            store.save(p)?;
        }
        Some(())
    }
    pub fn start(self: &Arc<Self>) {
        let players = self.clone();
        tokio::spawn(async move {
            let mut ticks = tokio::time::interval(Duration::from_millis(50));
            ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            let mut sampled = Instant::now();
            let mut count = 0u64;
            loop {
                ticks.tick().await;
                let Ok(mut state) = players.state.lock() else {
                    return;
                };
                if state.stopped {
                    return;
                }
                let Ok(mut play) = players.play.lock() else {
                    return;
                };
                play.party_tick(true);
                count += 1;
                let elapsed = sampled.elapsed();
                if elapsed >= Duration::from_secs(1) {
                    state.tps = (count as f64 / elapsed.as_secs_f64()).round() as u64;
                    count = 0;
                    sampled = Instant::now();
                }
            }
        });
    }
    fn now(&self) -> u64 {
        self.start.elapsed().as_millis() as u64 / 50
    }

    pub fn metrics(&self) -> Value {
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        json!({"tps": state.tps, "uptime": self.start.elapsed().as_secs()})
    }

    pub fn snapshot(&self) -> Value {
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let members: Vec<_> = state
            .directory
            .known
            .iter()
            .map(|(id, p)| {
                json!({
                    "id": id,
                    "name": p.name,
                    "banned": p.banned,
                    "permissions": p.permissions,
                    "online": state.live.contains_key(id),
                })
            })
            .collect();
        json!({
            "members": members,
            "chat": state.history.lines(),
            "online": state.live.len(),
            "tps": state.tps,
            "uptime": self.start.elapsed().as_secs(),
        })
    }

    fn disconnect(&self, state: &mut State, play: &mut Play, id: &str) {
        if let Some(active) = state.live.remove(id) {
            let number = active.session.number();
            play.depart(id, &number.to_string());
            let _ = state.authority.disconnect(active.session);
            self.roster.send_modify(|list| {
                list.remove(&number);
            });
            self.console
                .record("leave", &state.directory.known[id].name);
            if !state.stopped {
                active.connection.close(0u32.into(), b"");
            }
        }
    }

    pub fn moderate(
        &self,
        id: &str,
        action: &str,
        permissions: &[String],
    ) -> Result<(), &'static str> {
        let mut state = self.state.lock().map_err(|_| "unavailable")?;
        if state.stopped {
            return Err("unavailable");
        }
        if !state.directory.known.contains_key(id) {
            return Err("member");
        }
        let mut play = self.play.lock().map_err(|_| "unavailable")?;
        if action == "kick" {
            if !permissions.is_empty() {
                return Err("invalid");
            }
            if !state.live.contains_key(id) {
                return Err("offline");
            }
        } else {
            state.directory.change(id, action, permissions)?;
        }
        if let Some(active) = state.live.get(id) {
            if action == "permissions" {
                let rights = state.directory.known[id].has(BUILD);
                if !play.set_member_build(id, &active.session.number().to_string(), rights) {
                    self.disconnect(&mut state, &mut play, id);
                    return Err("unavailable");
                }
            } else if matches!(action, "kick" | "ban") {
                self.disconnect(&mut state, &mut play, id);
                self.save(&mut play).ok_or("storage")?;
            }
        }
        Ok(())
    }

    pub fn broadcast(&self, text: &str) -> Result<(), &'static str> {
        if !valid_text(text, 160) {
            return Err("invalid");
        }
        let mut state = self.state.lock().map_err(|_| "unavailable")?;
        if state.stopped {
            return Err("unavailable");
        }
        let packet = state.history.append(None, text);
        if !state.history.persist() {
            self.console.record("saveFailed", "");
        }
        let _ = self.chat.send(packet);
        Ok(())
    }

    fn say(&self, key: &str, session: Session, text: &str) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        if state.live.get(key).is_none_or(|p| p.session != session) || !valid_text(text, 160) {
            return;
        }
        let profile = &state.directory.known[key];
        if !profile.has(CHAT) {
            return;
        }
        let name = profile.name.clone();
        let _ = self
            .chat
            .send(state.history.append(Some((&name, session.number())), text));
        if !state.history.persist() {
            self.console.record("saveFailed", "");
        }
        self.console.changes.send_replace(());
    }

    pub fn shutdown(&self) -> Result<(), &'static str> {
        let mut state = self.state.lock().map_err(|_| "unavailable")?;
        if state.stopped {
            return Ok(());
        }
        let mut play = self.play.lock().map_err(|_| "unavailable")?;
        self.save(&mut play).ok_or("storage")?;
        state.stopped = true;
        for id in state.live.keys().cloned().collect::<Vec<_>>() {
            self.disconnect(&mut state, &mut play, &id);
        }
        Ok(())
    }

    fn admit(
        &self,
        key: &str,
        name: &str,
        connection: &Connection,
        pending: Pending,
        proof: Frame,
        takeover: bool,
    ) -> Result<Session, u16> {
        // Reserved lengths outside the allowed 1..=16384 roster frame size.
        const REFUSED: u16 = 0;
        const BANNED: u16 = u16::MAX;
        let mut state = self.state.lock().map_err(|_| REFUSED)?;
        if state.stopped {
            return Err(SWITCH);
        }
        let mut play = self.play.lock().map_err(|_| REFUSED)?;
        let session = state
            .authority
            .finish(pending, proof, self.now(), takeover)
            .map_err(|_| REFUSED)?;
        // Disclose membership policy only to the verified owner of this key.
        if state.directory.known.get(key).is_some_and(|p| p.banned) {
            let _ = state.authority.disconnect(session);
            return Err(BANNED);
        }
        self.disconnect(&mut state, &mut play, key);
        let id = session.number().to_string();
        // Avoid creating persistent entries for unauthenticated or over-capacity joins.
        let admitted = play.admit(&self.world.to_string(), key, &id, "", false)
            && state
                .directory
                .register(key, name)
                .is_ok_and(|build| play.set_member_build(key, &id, build));
        if !admitted {
            play.depart(key, &id);
            let _ = state.authority.disconnect(session);
            return Err(REFUSED);
        }
        state.live.insert(
            key.into(),
            Active {
                session,
                connection: connection.clone(),
            },
        );
        self.roster.send_modify(|list| {
            list.insert(session.number(), name.into());
        });
        self.console.record("join", name);
        Ok(session)
    }

    pub async fn join(
        self: Arc<Self>,
        connection: Connection,
        mut tx: SendStream,
        mut rx: RecvStream,
        offered: [u8; 66],
        takeover: bool,
        changed: watch::Receiver<()>,
    ) -> Option<Participant> {
        let mut key = [0; 32];
        rx.read_exact(&mut key).await.ok()?;
        let mut length = [0; 1];
        rx.read_exact(&mut length).await.ok()?;
        if !(1..=128).contains(&length[0]) {
            return None;
        }
        let mut name = vec![0; length[0] as usize];
        rx.read_exact(&mut name).await.ok()?;
        let name = String::from_utf8(name).ok()?;
        if !valid_text(&name, 32) {
            return None;
        }

        let hello = Frame::new(
            0,
            Scope::default(),
            Message::Hello {
                key,
                packs: offered[2..34].try_into().ok()?,
                registry: offered[34..].try_into().ok()?,
            },
        );
        let mut nonce = [0; 32];
        getrandom::fill(&mut nonce).ok()?;
        let pending = {
            let mut state = self.state.lock().ok()?;
            if state.stopped || changed.has_changed().ok()? {
                None
            } else {
                Some(state.authority.begin(hello, nonce, self.now()).ok()?)
            }
        };
        // The active world may have changed while the guest sent its identity.
        let Some(pending) = pending else {
            tx.write_all(b"NEXT").await.ok()?;
            tx.finish().await.ok()?;
            let _ = timeout(Duration::from_secs(1), connection.closed()).await;
            return None;
        };
        tx.write_all(b"LIVE").await.ok()?;
        let challenge = pending.challenge();
        let Message::Challenge { world, .. } = challenge.message else {
            return None;
        };
        let mut bytes = [0; 48];
        bytes[..8].copy_from_slice(&world.to_be_bytes());
        bytes[8..16].copy_from_slice(&challenge.session.to_be_bytes());
        bytes[16..].copy_from_slice(&nonce);
        tx.write_all(&bytes).await.ok()?;
        let mut signature = [[0; 32]; 2];
        rx.read_exact(signature.as_flattened_mut()).await.ok()?;
        let proof = Frame::new(
            challenge.session,
            Scope::default(),
            Message::Proof { signature },
        );
        let key = format!(
            "player/{}",
            key.iter().map(|v| format!("{v:02x}")).collect::<String>()
        );
        let result = if changed.has_changed().ok()? {
            Err(RECHECK)
        } else {
            self.admit(&key, &name, &connection, pending, proof, takeover)
        };
        let session = match result {
            Ok(session) => session,
            Err(code) => {
                tx.write_all(&code.to_be_bytes()).await.ok()?;
                tx.finish().await.ok()?;
                // Let the browser consume the refusal before the last connection handle drops.
                let _ = timeout(Duration::from_secs(1), connection.closed()).await;
                return None;
            }
        };
        Some(Participant {
            key,
            players: self,
            changed,
            session,
            connection,
            tx,
            rx,
        })
    }
}

pub struct Participant {
    key: String,
    players: Arc<Players>,
    changed: watch::Receiver<()>,
    session: Session,
    connection: Connection,
    tx: SendStream,
    rx: RecvStream,
}

impl Drop for Participant {
    fn drop(&mut self) {
        if let Ok(mut state) = self.players.state.lock()
            && state
                .live
                .get(&self.key)
                .is_some_and(|p| p.session == self.session)
            && let Ok(mut play) = self.players.play.lock()
        {
            self.players.disconnect(&mut state, &mut play, &self.key);
            let _ = self.players.save(&mut play);
        }
    }
}

impl Participant {
    pub async fn follow(mut self) -> Option<()> {
        let result = self.follow_live().await;
        // WebTransport QUIC close codes aren't delivered reliably as browser
        // close reasons. Send a reserved length on the ordered control stream.
        let stopped = self.players.state.lock().ok()?.stopped;
        if stopped || self.changed.has_changed().ok()? {
            let code = if stopped { SWITCH } else { RECHECK };
            let _ = timeout(Duration::from_secs(2), async {
                self.tx.write_all(&code.to_be_bytes()).await.ok()?;
                self.tx.finish().await.ok()?;
                self.connection.closed().await;
                Some(())
            })
            .await;
        }
        result
    }

    async fn follow_live(&mut self) -> Option<()> {
        let mut chat = self.players.chat.subscribe();
        let mut next_chat = 0;
        let mut roster = self.players.roster.subscribe();
        let mut input = [0; 2];
        let mut used = 0;
        let mut commands = 0;

        let mut pulse = tokio::time::interval(Duration::from_millis(50));
        pulse.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let id = self.session.number().to_string();
        let mut bulk = None::<tokio::task::JoinHandle<()>>;
        let mut interval = 0_u32;
        let mut updated = true;
        let mut received = 0;
        loop {
            if self.changed.has_changed().ok()? {
                return None;
            }
            if updated {
                updated = false;
                // Session numbers stay decimal strings at the JS boundary.
                if !roster.borrow().contains_key(&self.session.number()) {
                    return None;
                }
                let bytes = serde_json::to_vec(&*roster.borrow_and_update()).ok()?;
                let len = u16::try_from(bytes.len()).ok()?;
                timeout(Duration::from_secs(5), async {
                    self.tx.write_all(&len.to_be_bytes()).await?;
                    self.tx.write_all(&bytes).await
                })
                .await
                .ok()?
                .ok()?;
            }
            tokio::select! {
                _=pulse.tick()=>{
                 received=0; commands=0;
                 interval=interval.wrapping_add(1);
                 if interval%6==1&&bulk.as_ref().is_none_or(|t|t.is_finished()){
                   let bytes=self.players.play.lock().ok()?.patch_for(&self.key,&id)?;
                   let connection=self.connection.clone();
                   bulk=Some(tokio::spawn(async move{
                    let _=timeout(Duration::from_secs(3),async{
                      let mut out=connection.open_uni().await.ok()?.await.ok()?;
                      out.write_all(bytes.as_bytes()).await.ok()?;
                      out.finish().await.ok()
                    }).await;
                   }));
                 }
                 let pose=self.players.play.lock().ok()?.pose_for(&self.key,&id,f32::NAN)?;
                 if pose.len()<=self.connection.max_datagram_size()?{self.connection.send_datagram(pose.as_bytes()).ok()?;}
                }
                packet=self.connection.receive_datagram(), if received<8=>{
                  received+=1;
                  let packet=packet.ok()?;
                  if let Ok(text)=std::str::from_utf8(&packet){
                    let mut play=self.players.play.lock().ok()?;
                    if self.changed.has_changed().ok()? {return None;}
                    play.drive(&self.key,&id,text);
                  }
                }
                message=chat.recv()=>{
                   let line=message.ok()?;
                   timeout(Duration::from_secs(2),async{
                     self.tx.write_all(&(line.len() as u16).to_be_bytes()).await?;
                     self.tx.write_all(line.as_bytes()).await
                   }).await.ok()?.ok()?;
                }
                _ = self.connection.closed() => return None,
                count=self.rx.read(&mut input[used..]),if commands<4=>{
                 used+=count.ok()??;
                 if used<2{continue}
                 used=0;
                 commands+=1;
                 let size=u16::from_be_bytes(input) as usize;
                 if !(1..=1024).contains(&size){return None}
                 let mut data=vec![0;size];
                 timeout(Duration::from_secs(2),self.rx.read_exact(&mut data)).await.ok()?.ok()?;
                 if self.changed.has_changed().ok()? {return None;}
                 let text=std::str::from_utf8(&data).ok()?;
                 if let Ok(value)=serde_json::from_str::<serde_json::Value>(text)
                  && let Some(say)=value["say"].as_str(){
                    let now=self.players.now();
                    if now>=next_chat{
                      next_chat=now+10;
                      self.players.say(&self.key,self.session,say);
                    }
                    continue
                 }
                 let (receipt,last)={
                    let mut play=self.players.play.lock().ok()?;
                    if self.changed.has_changed().ok()? || play.active_session(&self.key).as_deref()!=Some(id.as_str()) {return None;}
                    let result=play.order(&self.key,&id,text);
                    self.players.save(&mut play)?;
                    (result,play.last_order(&self.key,&id)?)
                 };
                 let reply=serde_json::json!({"receipt":receipt,"last":last}).to_string();
                 timeout(Duration::from_secs(2),async{
                    self.tx.write_all(&(reply.len() as u16).to_be_bytes()).await?;
                    self.tx.write_all(reply.as_bytes()).await
                 }).await.ok()?.ok()?;
                },
                changed = roster.changed() => {changed.ok()?;updated=true},
            }
        }
    }
}

#[cfg(test)]
#[test]
fn stopped_world_rejects_administration_and_sends_no_more_messages() {
    let root = std::env::temp_dir().join(format!("cv-shutdown-{}", getrandom::u64().unwrap()));
    std::fs::create_dir(&root).unwrap();
    let bytes = crate::world::tests::profile("coast");
    let (play, catalog) = crate::world::open(&bytes[..], 42).unwrap();
    let players = Players::from_store(
        play,
        None,
        12,
        [2; 32],
        &catalog,
        &root,
        Console::open(&root).unwrap(),
    )
    .unwrap();
    let mut messages = players.chat.subscribe();
    let id = format!("player/{}", "5".repeat(64));
    players
        .state
        .lock()
        .unwrap()
        .directory
        .register(&id, "River")
        .unwrap();
    players
        .moderate(&id, "permissions", &[BUILD.into()])
        .unwrap();
    assert_eq!(players.moderate(&id, "kick", &[]), Err("offline"));
    players.broadcast("Maintenance").unwrap();
    let packet: Value = serde_json::from_str(&messages.try_recv().unwrap()).unwrap();
    assert_eq!(packet["chat"]["system"], true);
    players.shutdown().unwrap();
    assert_eq!(players.broadcast("old"), Err("unavailable"));
    assert_eq!(players.moderate(&id, "ban", &[]), Err("unavailable"));
    assert!(messages.try_recv().is_err());
    assert_eq!(players.snapshot()["members"][0]["banned"], false);
    std::fs::remove_dir_all(root).unwrap();
}
