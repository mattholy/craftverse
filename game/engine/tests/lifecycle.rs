use craftverse_engine::{Engine, EngineError, Host, Scene};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering::SeqCst},
        mpsc,
    },
    thread,
};

type Callback = fn();

#[derive(Clone, Default)]
struct TestHost {
    callbacks: Rc<RefCell<Vec<Callback>>>,
    workers: Arc<AtomicUsize>,
}

struct Registration {
    host: TestHost,
    stop: mpsc::Sender<()>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Host for TestHost {
    type Registration = Registration;

    fn activate(&mut self) -> Registration {
        self.callbacks.borrow_mut().push(|| {});
        let workers = self.workers.clone();
        let (stop, rx) = mpsc::channel();
        let (ready, started) = mpsc::channel();
        let worker = thread::spawn(move || {
            workers.fetch_add(1, SeqCst);
            ready.send(()).unwrap();
            rx.recv().unwrap();
            workers.fetch_sub(1, SeqCst);
        });
        started.recv().unwrap();
        Registration {
            host: self.clone(),
            stop,
            worker: Some(worker),
        }
    }
}

impl Drop for Registration {
    fn drop(&mut self) {
        self.host.callbacks.borrow_mut().pop().unwrap();
        self.stop.send(()).unwrap();
        self.worker.take().unwrap().join().unwrap();
    }
}

impl TestHost {
    fn check(&self, expected: usize) {
        assert_eq!(self.callbacks.borrow().len(), expected);
        assert_eq!(self.workers.load(SeqCst), expected);
    }
}

#[test]
fn repeated_lifecycle_releases_callbacks_and_joins_workers() {
    let host = TestHost::default();
    let scene = Scene {
        track_length: 8.try_into().unwrap(),
        start: 3,
    };
    let invalid = Err(EngineError::InvalidTransition);
    for _ in 0..20 {
        let mut engine = Engine::new(host.clone());
        assert_eq!(engine.resume(), invalid);
        assert_eq!(engine.step(), invalid);
        host.check(0);
        engine.initialize(scene).unwrap();
        assert_eq!(engine.initialize(scene), invalid);
        engine.step().unwrap();
        host.check(1);
        let snapshot = engine.snapshot().unwrap();
        engine.pause().unwrap();
        assert_eq!(engine.pause(), invalid);
        assert_eq!(engine.step(), invalid);
        host.check(0);
        engine.resume().unwrap();
        assert_eq!(engine.resume(), invalid);
        assert_eq!(engine.snapshot().unwrap(), snapshot);
        engine.step().unwrap();
        assert_eq!(engine.snapshot().unwrap().tick, 2);
        host.check(1);
        engine.destroy();
        host.check(0);
    }
    let mut engine = Engine::new(host.clone());
    engine.initialize(scene).unwrap();
    drop(engine);
    host.check(0);
}

#[test]
fn device_failure_preserves_the_running_world_for_retry() {
    use craftverse_engine::{Recovery, RenderSnapshot, Renderer};
    struct Device(bool);
    impl Renderer for Device {
        fn render(&mut self, _: RenderSnapshot) -> Result<(), EngineError> {
            if self.0 {
                Ok(())
            } else {
                Err(EngineError::DeviceUnavailable("offline".into()))
            }
        }
    }
    let host = TestHost::default();
    let mut engine = Engine::new(host.clone());
    engine
        .initialize(Scene {
            track_length: 8.try_into().unwrap(),
            start: 1,
        })
        .unwrap();
    engine.step().unwrap();
    let before = engine.snapshot().unwrap();
    assert_eq!(
        engine.render(&mut Device(false)).unwrap_err().recovery(),
        Recovery::ReinitializeDevice
    );
    engine.render(&mut Device(true)).unwrap();
    assert_eq!(engine.snapshot().unwrap(), before);
    host.check(1);
    engine.destroy();
    host.check(0);
}
