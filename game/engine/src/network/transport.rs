use super::*;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    OrderedStream,
    IndependentStream,
    Datagram,
    DataChannel {
        lane: Lane,
        ordered: bool,
        max_retransmits: Option<u16>,
    },
}
pub trait Transport {
    fn route(&self, lane: Lane) -> Route;
    fn receive(&self, route: Route, bytes: &[u8]) -> Result<Frame, Fault> {
        let lane = [Lane::Control, Lane::Chunk, Lane::Realtime]
            .into_iter()
            .find(|&lane| self.route(lane) == route)
            .ok_or(Fault::Invalid)?;
        Frame::decode(lane, bytes)
    }
}
pub struct WebTransport;
impl Transport for WebTransport {
    fn route(&self, lane: Lane) -> Route {
        match lane {
            Lane::Control => Route::OrderedStream,
            Lane::Chunk => Route::IndependentStream,
            Lane::Realtime => Route::Datagram,
        }
    }
}
pub struct WebRtc;
impl Transport for WebRtc {
    fn route(&self, lane: Lane) -> Route {
        let realtime = lane == Lane::Realtime;
        Route::DataChannel {
            lane,
            ordered: !realtime,
            max_retransmits: realtime.then_some(0),
        }
    }
}
pub trait CommandHost {
    fn handle(&mut self, s: Session, f: Frame) -> Result<Frame, Fault>;
}
impl CommandHost for Authority {
    fn handle(&mut self, s: Session, f: Frame) -> Result<Frame, Fault> {
        self.execute(s, f)
    }
}
pub fn dispatch(
    host: &mut impl CommandHost,
    s: Session,
    adapter: &impl Transport,
    route: Route,
    bytes: &[u8],
) -> Result<(Route, Vec<u8>), Fault> {
    let response = host.handle(s, adapter.receive(route, bytes)?)?;
    Ok((adapter.route(response.message.lane()), response.encode()))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn routes_are_disjoint() {
        assert_eq!(
            WebRtc.route(Lane::Realtime),
            Route::DataChannel {
                lane: Lane::Realtime,
                ordered: false,
                max_retransmits: Some(0)
            }
        );
        assert_eq!(WebTransport.route(Lane::Chunk), Route::IndependentStream);
        for adapter in [&WebRtc as &dyn Transport, &WebTransport] {
            let mut r = Replica::default();
            r.bind(1, Scope::default());
            let f = Frame::new(
                1,
                Scope::default(),
                Message::Delta {
                    chunk: 5,
                    base: 7,
                    revision: 8,
                    value: 9,
                },
            );
            assert_eq!(
                adapter.receive(adapter.route(Lane::Chunk), &f.encode()),
                Err(Fault::Invalid)
            );
            let decoded = adapter
                .receive(adapter.route(Lane::Control), &f.encode())
                .unwrap();
            assert!(r.receive(decoded).unwrap().is_some());
        }
    }
}
