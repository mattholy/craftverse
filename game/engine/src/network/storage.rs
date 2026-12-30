use super::Fault;
use std::sync::Arc;

/// Private capability for deferred save work. No writer is captured by the job.
#[derive(Clone)]
pub struct SaveTicket(Arc<()>);
#[derive(Default)]
pub struct StorageGate<W> {
    writer: Option<(SaveTicket, W)>,
}
impl<W> StorageGate<W> {
    pub fn guest() -> Self {
        Self { writer: None }
    }
    pub fn leave(&mut self) {
        self.writer = None;
    }
    pub fn host(&mut self, writer: W) -> SaveTicket {
        let ticket = SaveTicket(Arc::new(()));
        self.writer = Some((ticket.clone(), writer));
        ticket
    }
    pub fn commit<T>(
        &mut self,
        ticket: &SaveTicket,
        write: impl FnOnce(&mut W) -> T,
    ) -> Result<T, Fault> {
        let Some((active, writer)) = &mut self.writer else {
            return Err(Fault::Denied);
        };
        if !Arc::ptr_eq(&active.0, &ticket.0) {
            return Err(Fault::Stale);
        }
        Ok(write(writer))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guest_and_late_saves_never_reach_a_writer() {
        let mut gate = StorageGate::guest();
        let old = gate.host(vec![1]);
        gate.commit(&old, |w| w.push(2)).unwrap();
        gate.leave();
        assert_eq!(gate.commit(&old, |_| panic!()), Err(Fault::Denied));
        let new = gate.host(vec![3]);
        assert_eq!(gate.commit(&old, |_| panic!()), Err(Fault::Stale));
        assert_eq!(gate.commit(&new, |w| w.clone()), Ok(vec![3]));
    }
}
