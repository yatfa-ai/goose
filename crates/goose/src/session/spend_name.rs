//! The readable name a session's model calls are recorded under, sent to the provider
//! in place of the session id: `<name>-<MMDD>-<HHMM>`, plus `_N` for a repeat.
//!
//! `/clear` starts a new name while the session id stays, because clients hold on to
//! the id. A subagent's id already is its name, so `delegate` reports the same string
//! that its calls are recorded under.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use anyhow::Result;
use chrono::{DateTime, Local, Utc};
use serde::{Deserialize, Serialize};

use crate::session::{ExtensionState, Session, SessionManager, SessionType};

const UNNAMED: &str = "goose";
const MAX_NAME_LEN: usize = 64;

static CURRENT: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Default::default);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpendName {
    /// A forked or imported session copies this state and must not keep the name.
    session_id: String,
    stamp: String,
    repeat: u32,
}

impl ExtensionState for SpendName {
    const EXTENSION_NAME: &'static str = "spend_name";
    const VERSION: &'static str = "v0";
}

impl SpendName {
    fn of(session: &Session) -> Option<Self> {
        Self::from_extension_data(&session.extension_data)
            .filter(|name| name.session_id == session.id)
    }

    fn at_start_of(session: &Session) -> Self {
        Self {
            session_id: session.id.clone(),
            stamp: stamp(&session_label(session), session.created_at),
            repeat: 0,
        }
    }

    pub fn after_clear(session: &Session) -> Self {
        let previous = Self::of(session).unwrap_or_else(|| Self::at_start_of(session));
        let stamp = stamp(&session_label(session), Utc::now());
        let repeat = if stamp == previous.stamp {
            previous.repeat + 1
        } else {
            0
        };
        Self {
            session_id: session.id.clone(),
            stamp,
            repeat,
        }
    }

    pub async fn save(&self, session_manager: &SessionManager) -> Result<()> {
        session_manager
            .set_extension_value(
                &self.session_id,
                Self::EXTENSION_NAME,
                Self::VERSION,
                self.to_value()?,
            )
            .await
    }
}

/// Makes the session's model calls go out under its current name.
pub(crate) async fn activate(session_manager: &SessionManager, session_id: &str) -> Result<()> {
    let session = session_manager.get_session(session_id, false).await?;
    if session.session_type == SessionType::SubAgent {
        return Ok(());
    }
    let name = match SpendName::of(&session) {
        Some(name) => name,
        None => {
            let name = SpendName::at_start_of(&session);
            name.save(session_manager).await?;
            name
        }
    };
    CURRENT
        .lock()
        .unwrap()
        .insert(session.id, numbered(&name.stamp, name.repeat));
    Ok(())
}

pub(crate) fn deactivate(session_id: &str) {
    CURRENT.lock().unwrap().remove(session_id);
}

pub(crate) fn current(session_id: &str) -> Option<String> {
    CURRENT.lock().unwrap().get(session_id).cloned()
}

pub(crate) fn current_or_id(session_id: &str) -> String {
    current(session_id).unwrap_or_else(|| session_id.to_string())
}

pub(crate) fn subagent_stamp(parent: &Session) -> String {
    stamp(&format!("{}-sub", session_label(parent)), Utc::now())
}

pub(crate) fn numbered(stamp: &str, repeat: u32) -> String {
    if repeat == 0 {
        stamp.to_string()
    } else {
        format!("{stamp}_{repeat}")
    }
}

fn stamp(label: &str, at: DateTime<Utc>) -> String {
    format!("{label}-{}", at.with_timezone(&Local).format("%m%d-%H%M"))
}

/// Only a name someone chose: a generated one changes while the session runs.
fn session_label(session: &Session) -> String {
    if !session.user_set_name {
        return UNNAMED.to_string();
    }
    let label = session
        .name
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
        .chars()
        .take(MAX_NAME_LEN)
        .collect::<String>();
    let label = label.trim_end_matches('-');
    if label.is_empty() {
        UNNAMED.to_string()
    } else {
        label.to_string()
    }
}
