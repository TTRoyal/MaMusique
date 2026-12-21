//! Chargement en arrière-plan : un thread fait l'appel, l'interface lit le résultat quand il arrive.

use std::sync::{Arc, Mutex};

pub type Res<T> = Arc<Result<T, String>>;

pub struct Load<T> {
    slot: Arc<Mutex<Option<Res<T>>>>,
}

impl<T> Clone for Load<T> {
    fn clone(&self) -> Self {
        Load { slot: self.slot.clone() }
    }
}

impl<T: Send + Sync + 'static> Load<T> {
    pub fn spawn(ctx: &egui::Context, f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Self {
        let slot = Arc::new(Mutex::new(None));
        let s2 = slot.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let r = f();
            *s2.lock().unwrap() = Some(Arc::new(r));
            ctx.request_repaint();
        });
        Load { slot }
    }

    pub fn ready(v: T) -> Self {
        Load { slot: Arc::new(Mutex::new(Some(Arc::new(Ok(v))))) }
    }

    pub fn get(&self) -> Option<Res<T>> {
        self.slot.lock().unwrap().clone()
    }

    pub fn ok(&self) -> Option<Arc<T>>
    where
        T: Clone,
    {
        match self.get() {
            Some(r) => r.as_ref().as_ref().ok().map(|v| Arc::new(v.clone())),
            None => None,
        }
    }
}
