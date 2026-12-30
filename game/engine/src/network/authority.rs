#[path = "auth.rs"]
mod auth;
#[path = "limits.rs"]
mod limits;
use super::*;
pub use auth::*;
use std::collections::BTreeMap;

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub struct Session {
    host: [u8; 32],
    world: u64,
    pub(super) key: Key,
    pub(super) number: u64,
}
impl Session {
    pub fn number(self) -> u64 {
        self.number
    }
}

#[derive(Default)]
struct Role {
    budget: limits::Budget,
    motion: limits::Motion,
    destination: Option<u32>,
    active: u64,
    last_admitted: u64,
    inventory: u32,
    scope: Scope,
    receipts: BTreeMap<u64, (Action, Frame)>,
}

impl Role {
    fn rebind(&mut self, number: u64) {
        self.active = number;
        self.last_admitted = number;
        self.destination = None;
        self.motion = limits::Motion::at(self.motion.position);
    }
}
/// One authoritative world. The sample container holds one type of material.
/// The network adapter supplies an admitted connection, never a player from a command.
pub struct Authority {
    tick: u64,
    host: [u8; 32],
    world: u64,
    last: u64,
    stocks: BTreeMap<u32, u32>,
    packs: [u8; 32],
    registry: [u8; 32],
    roles: BTreeMap<Key, Role>,
}
impl Authority {
    pub fn new(
        world: u64,
        stock: u32,
        host: [u8; 32],
        packs: [u8; 32],
        registry: [u8; 32],
    ) -> Self {
        Self {
            host,
            world,
            stocks: BTreeMap::from([(0, stock)]),
            packs,
            registry,
            tick: 0,
            last: 0,
            roles: BTreeMap::new(),
        }
    }
    pub fn world(&self) -> u64 {
        self.world
    }
    pub fn stock(&self) -> u32 {
        self.stocks[&0]
    }
    /// Reliable baseline for a new connection, including the command high-water mark.
    pub fn ready(&self, s: Session) -> Result<Frame, Fault> {
        let r = self.role(s)?;
        Ok(Frame::new(
            s.number,
            r.scope,
            Message::Ready {
                last_command: r.receipts.last_key_value().map(|(&id, _)| id),
                tick: self.tick,
                inventory: r.inventory,
                position: r.motion.position,
            },
        ))
    }
    pub fn inventory(&self, s: Session) -> Result<u32, Fault> {
        Ok(self.role(s)?.inventory)
    }
    pub fn scope(&self, s: Session) -> Result<Scope, Fault> {
        Ok(self.role(s)?.scope)
    }
    /// Only the host grants a destination after validating a portal or admin request.
    pub fn allow_travel(&mut self, s: Session, target: u32) -> Result<(), Fault> {
        if self.role(s)?.scope.dimension == target {
            return Err(Fault::Invalid);
        }
        self.roles.get_mut(&s.key).unwrap().destination = Some(target);
        Ok(())
    }
    fn role(&self, s: Session) -> Result<&Role, Fault> {
        self.roles
            .get(&s.key)
            .filter(|r| s.host == self.host && s.world == self.world && r.active == s.number)
            .ok_or(Fault::Session)
    }
    /// Host-only admission after identity verification. Replacement invalidates the old handle.
    #[cfg(test)]
    fn admit(&mut self, key: Key) -> Result<Session, Fault> {
        let s = self.reserve(key)?;
        let r = self.roles.entry(key).or_default();
        r.rebind(s.number);
        Ok(s)
    }
    fn reserve(&mut self, key: Key) -> Result<Session, Fault> {
        self.last = self.last.checked_add(1).ok_or(Fault::Limit)?;

        Ok(Session {
            host: self.host,
            world: self.world,
            key,
            number: self.last,
        })
    }
    pub fn disconnect(&mut self, s: Session) -> Result<(), Fault> {
        self.role(s)?;
        self.roles.get_mut(&s.key).unwrap().active = 0;
        Ok(())
    }
    pub fn execute(&mut self, s: Session, frame: Frame) -> Result<Frame, Fault> {
        self.role(s)?;
        if frame.session != s.number {
            return Err(Fault::Session);
        }
        let Message::Command { id, action } = frame.message else {
            return Err(Fault::Invalid);
        };
        let role = self.roles.get_mut(&s.key).unwrap();
        if role.budget.commands >= 8 {
            return Err(Fault::Limit);
        }
        role.budget.commands += 1;
        if frame.scope != role.scope {
            return Err(Fault::Stale);
        }
        if let Some(&(original, reply)) = role.receipts.get(&id) {
            if original != action {
                return Err(Fault::Conflict);
            }
            return Ok(Frame::new(s.number, reply.scope, reply.message));
        }

        // Reliable ordered commands use monotonic IDs across reconnects.
        // Retired IDs must never become executable again.
        if role
            .receipts
            .last_key_value()
            .is_some_and(|(&last, _)| id <= last)
        {
            return Err(Fault::Stale);
        }
        if role.receipts.len() >= 4096 {
            role.receipts.pop_first();
        }
        let stock = self.stocks.entry(role.scope.dimension).or_default();
        let moved = match action {
            Action::Take(n) => transfer(stock, &mut role.inventory, n),
            Action::Deposit(n) => transfer(&mut role.inventory, stock, n),
            Action::Travel(target) if role.destination == Some(target) => {
                role.scope = Scope {
                    dimension: target,
                    generation: role.scope.generation.checked_add(1).ok_or(Fault::Limit)?,
                };
                role.destination = None;
                role.motion = limits::Motion::default();
                true
            }
            Action::Travel(_) => false,
        };
        let result = if moved {
            Message::Ack {
                id,
                inventory: role.inventory,
            }
        } else {
            Message::Error {
                id,
                reason: Fault::Denied,
            }
        };
        let reply = Frame::new(s.number, role.scope, result);
        role.receipts.insert(id, (action, reply));
        Ok(reply)
    }
}
fn transfer(from: &mut u32, to: &mut u32, n: u16) -> bool {
    let n = u32::from(n);
    if n == 0 || *from < n {
        return false;
    }
    let Some(sum) = to.checked_add(n) else {
        return false;
    };
    *from -= n;
    *to = sum;
    true
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retired_commands_never_become_new() {
        let mut h = Authority::new(1, 5000, [1; 32], [2; 32], [3; 32]);
        let s = h.admit(identity::fixture(7)).unwrap();
        let take = |id| {
            Frame::new(
                s.number,
                Scope::default(),
                Message::Command {
                    id,
                    action: Action::Take(1),
                },
            )
        };
        for id in 1..=4097 {
            h.advance_tick().unwrap();
            h.execute(s, take(id)).unwrap();
        }
        assert_eq!(h.execute(s, take(1)), Err(Fault::Stale));
        assert_eq!(
            h.execute(s, take(2)).unwrap().message,
            Message::Ack {
                id: 2,
                inventory: 2
            }
        );
        assert!(matches!(
            h.ready(s).unwrap().message,
            Message::Ready {
                last_command: Some(4097),
                inventory: 4097,
                ..
            }
        ));
        assert_eq!(h.stock(), 903);
    }
    #[test]
    fn contested_item_and_lost_ack() {
        let mut host = Authority::new(1, 1, [3; 32], [2; 32], [3; 32]);
        let a = host.admit(identity::fixture(1)).unwrap();
        let b = host.admit(identity::fixture(2)).unwrap();
        let request = |s: Session, action| {
            Frame::new(
                s.number,
                Scope::default(),
                Message::Command { id: 5, action },
            )
        };
        let take = |s| request(s, Action::Take(1));
        let ack = host.execute(a, take(a)).unwrap();
        let mut other = Authority::new(9, 0, [3; 32], [2; 32], [3; 32]);
        let same = other.admit(a.key).unwrap();
        assert_eq!(other.inventory(same), Ok(0));
        assert_eq!(other.inventory(a), Err(Fault::Session));
        assert_eq!(host.execute(b, take(a)), Err(Fault::Session));
        assert!(matches!(
            host.execute(b, take(b)).unwrap().message,
            Message::Error { .. }
        ));
        let next = host.admit(a.key).unwrap();
        assert_eq!(host.execute(a, take(a)), Err(Fault::Session));
        assert_eq!(host.execute(next, take(next)).unwrap().message, ack.message);
        assert_eq!(
            host.execute(next, request(next, Action::Deposit(1))),
            Err(Fault::Conflict)
        );
        assert_eq!(
            (host.inventory(next), host.inventory(b), host.stock()),
            (Ok(1), Ok(0), 0)
        );
        assert_eq!(
            host.execute(next, Frame::new(next.number, Scope::default(), ack.message)),
            Err(Fault::Invalid)
        );
    }
}
