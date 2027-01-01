//! One admission authority and one presence list per temporary world.
//! Never hold the authority lock while waiting for a browser.
use craftverse_engine::network::{Authority, Frame, Message, Scope, Session};
use craftverse_session::Play;
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::{sync::watch, time::timeout};
use wtransport::{Connection, RecvStream, SendStream};

type Roster = BTreeMap<u64, String>;

pub struct Players {
    store: Mutex<Option<crate::checkpoint::Store>>,
    play: Mutex<Play>,
    authority: Mutex<Authority>,
    chat: tokio::sync::broadcast::Sender<String>,
    roster: watch::Sender<Roster>,
    start: Instant,
}

impl Players {
    pub fn new(mut play: Play, host: [u8; 32], catalog: &[u8; 66]) -> Option<Arc<Self>> {
        let (store, world) = if let Some(root) = std::env::var_os("CV_WORLD_DIR") {
            let (store, world) = crate::checkpoint::Store::open(root.into(), &mut play)?;
            (Some(store), world)
        } else {
            (None, getrandom::u64().ok()?)
        };
        Some(Arc::new(Self {
            store: Mutex::new(store),
            play: Mutex::new(play),
            authority: Mutex::new(Authority::new(
                world,
                0,
                host,
                catalog[2..34].try_into().ok()?,
                catalog[34..].try_into().ok()?,
            )),
            chat: tokio::sync::broadcast::channel(32).0,
            roster: watch::channel(Roster::new()).0,
            start: Instant::now(),
        }))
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
            loop {
                ticks.tick().await;
                if let Ok(mut play) = players.play.lock() {
                    play.party_tick(true);
                }
            }
        });
    }
    fn now(&self) -> u64 {
        self.start.elapsed().as_millis() as u64 / 50
    }

    pub async fn join(
        self: Arc<Self>,
        connection: Connection,
        mut tx: SendStream,
        mut rx: RecvStream,
        offered: [u8; 66],
        takeover: bool,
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
        if name.trim().is_empty()
            || name.encode_utf16().count() > 32
            || name.chars().any(char::is_control)
        {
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
        let pending = self
            .authority
            .lock()
            .ok()?
            .begin(hello, nonce, self.now())
            .ok()?;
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
        let result = self
            .authority
            .lock()
            .ok()?
            .finish(pending, proof, self.now(), takeover);
        let Ok(session) = result else {
            tx.write_all(&[0, 0]).await.ok()?;
            tx.finish().await.ok()?;
            // Let the browser consume the refusal before the last connection handle drops.
            let _ = timeout(Duration::from_secs(1), connection.closed()).await;
            return None;
        };
        let key = format!(
            "player/{}",
            key.iter().map(|v| format!("{v:02x}")).collect::<String>()
        );
        let old = self.play.lock().ok()?.active_session(&key);
        if !self.play.lock().ok()?.admit(
            "temporary",
            &key,
            &session.number().to_string(),
            "",
            std::env::var("CV_ROLE").as_deref() == Ok("builder"),
        ) {
            let _ = self.authority.lock().ok()?.disconnect(session);
            return None;
        }
        self.roster.send_modify(|list| {
            if let Some(old) = old.and_then(|s| s.parse::<u64>().ok()) {
                list.remove(&old);
            }
            list.insert(session.number(), name);
        });
        Some(Participant {
            key,
            players: self,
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
    session: Session,
    connection: Connection,
    tx: SendStream,
    rx: RecvStream,
}

impl Drop for Participant {
    fn drop(&mut self) {
        if let Ok(mut p) = self.players.play.lock() {
            p.depart(&self.key, &self.session.number().to_string());
            let _ = self.players.save(&mut p);
        }
        self.players.roster.send_modify(|list| {
            list.remove(&self.session.number());
        });
        if let Ok(mut authority) = self.players.authority.lock() {
            let _ = authority.disconnect(self.session);
        }
    }
}

impl Participant {
    pub async fn follow(mut self) -> Option<()> {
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
                  if let Ok(text)=std::str::from_utf8(&packet){self.players.play.lock().ok()?.drive(&self.key,&id,text);}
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
                 let text=std::str::from_utf8(&data).ok()?;
                 if let Ok(value)=serde_json::from_str::<serde_json::Value>(text)
                  && let Some(say)=value["say"].as_str(){
                    let now=self.players.now();
                    if now>=next_chat&&!say.trim().is_empty()&&say.encode_utf16().count()<=160&&!say.chars().any(char::is_control){
                      next_chat=now+10;
                      let name=roster.borrow().get(&self.session.number())?.clone();
                      let line=serde_json::json!({"chat":{"name":name,"id":id,"text":say}}).to_string();
                      let _=self.players.chat.send(line);
                    }
                    continue
                 }
                 let receipt={
                    let mut play=self.players.play.lock().ok()?;
                    let result=play.order(&self.key,&id,text);
                    self.players.save(&mut play)?;
                    result
                 };
                 let reply=serde_json::json!({"receipt":receipt}).to_string();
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
