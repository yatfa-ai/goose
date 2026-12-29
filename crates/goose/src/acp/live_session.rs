use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;

/// The session an interactive `goose run` is driving. `/clear` replaces it, from the
/// pane or from an attached client, and the other side follows.
pub struct LiveSession {
    current: Mutex<String>,
    replaced: Mutex<HashSet<String>>,
    /// Held while extensions load at startup and while the session is being replaced.
    pub switching: Arc<tokio::sync::Mutex<()>>,
}

impl LiveSession {
    pub fn new(session_id: String) -> Self {
        Self {
            current: Mutex::new(session_id),
            replaced: Mutex::default(),
            switching: Arc::default(),
        }
    }

    pub fn id(&self) -> String {
        self.current.lock().unwrap().clone()
    }

    pub fn replace(&self, session_id: String) {
        let mut replaced = self.replaced.lock().unwrap();
        // The id of a session deleted from the store can be given out again.
        replaced.remove(&session_id);
        replaced.insert(std::mem::replace(
            &mut *self.current.lock().unwrap(),
            session_id,
        ));
    }

    pub fn is_replaced(&self, session_id: &str) -> bool {
        self.replaced.lock().unwrap().contains(session_id)
    }
}

/// Replaces the live session with an empty one and returns the new id.
pub type StartNewSession =
    Arc<dyn Fn() -> BoxFuture<'static, anyhow::Result<String>> + Send + Sync>;
