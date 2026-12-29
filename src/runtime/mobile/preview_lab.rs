//! Real Studio job dispatch and View publication, with no hardware output worker.
use super::*;
#[cfg(feature = "mobile-trust-panel-lab")]
use serde_json::Value;

pub(crate) struct Engine {
    runtime: Runtime,
    sent: Arc<AtomicU64>,
    rx: mpsc::Receiver<Delivery>,
    pub(crate) control: Control,
    pub(crate) published: Arc<Mutex<View>>,
    revision: u64,
}
impl Engine {
    pub(crate) fn new() -> Self {
        let mut runtime = Runtime::without_devices("Synthetic owner panel".into());
        runtime.look.scene = Scene::Aurora;
        runtime.view.scene = Scene::Aurora;
        runtime.view.mobile.capture(&runtime.look);
        runtime.commit_mobile_history(None, false);
        let (tx, rx) = mpsc::channel();
        let sent = Arc::new(AtomicU64::new(0));
        Self {
            control: Control::new(tx, sent.clone(), Arc::default()),
            published: Arc::new(Mutex::new(runtime.view.clone())),
            revision: 0,
            runtime,
            sent,
            rx,
        }
    }
    pub(crate) fn apply(&mut self, epoch: u64) {
        let delivery = self.rx.try_recv().expect("one typed mobile command");
        self.runtime.view.source_epoch = epoch;
        Self::dispatch(
            delivery,
            &mut self.runtime,
            &self.sent,
            &mut self.revision,
            &self.published,
        );
    }

    #[cfg(all(feature = "mobile-trust-router", feature = "mobile-trust-panel-lab"))]
    pub(crate) fn browser_studio(epoch: u64) -> (TrustedStudio, thread::JoinHandle<()>) {
        let (ready, target) = mpsc::sync_channel(1);
        let worker = thread::spawn(move || {
            let Self {
                mut runtime,
                sent,
                rx,
                control,
                published,
                mut revision,
            } = Self::new();
            runtime.view.source_epoch = epoch;
            *published.lock().unwrap() = runtime.view.clone();
            ready
                .send(TrustedStudio {
                    view: published.clone(),
                    control,
                })
                .unwrap();
            while let Ok(delivery) = rx.recv() {
                Self::dispatch(delivery, &mut runtime, &sent, &mut revision, &published);
            }
        });
        (target.recv().expect("isolated Studio renderer"), worker)
    }

    fn dispatch(
        delivery: Delivery,
        runtime: &mut Runtime,
        sent: &AtomicU64,
        revision: &mut u64,
        view: &Mutex<View>,
    ) {
        let Command::Mobile(job) = delivery.cmd else {
            panic!("mobile command required")
        };
        let prior = *revision;
        let changed = job
            .run(runtime, sent, delivery.ticket, revision, view)
            .unwrap();
        assert_eq!(*revision, prior + u64::from(changed));
        if changed {
            assert_eq!(
                view.lock().unwrap().mobile.receipt,
                Some((*revision, delivery.ticket))
            );
        }
        assert!(runtime.outputs.is_empty() && runtime.sdk.is_none() && runtime.lamp.is_none());
    }

    #[cfg(feature = "mobile-trust-panel-lab")]
    pub(crate) fn readback(view: &Mutex<View>) -> Option<Value> {
        Snapshot::from_view(&*view.lock().ok()?)
            .as_ref()
            .map(Snapshot::public_preview)
    }

    pub(super) fn snapshot(&self) -> Snapshot {
        Snapshot::from_view(&self.published.lock().unwrap()).expect("inert published preview")
    }

    #[cfg(any(
        feature = "mobile-trust-preview-lab",
        all(feature = "mobile-trust-router", feature = "mobile-trust-lab")
    ))]
    pub(crate) fn brightness(&self) -> u8 {
        self.runtime.look.level
    }
}
