//! Session ids that say whose session it is and when it started:
//! `<name>-<MMDD>-<HHMM>`, plus `_N` when the minute is taken.

use std::path::PathBuf;

use anyhow::Result;
use chrono::Local;

use super::session_manager::SessionCreationError;
use super::{Session, SessionManager, SessionType};
use crate::config::GooseMode;

const UNNAMED: &str = "goose";
const MAX_LABEL_CHARS: usize = 64;

impl SessionManager {
    pub async fn create_named_session(
        &self,
        working_dir: PathBuf,
        name: String,
        session_type: SessionType,
        goose_mode: GooseMode,
    ) -> Result<Session> {
        let session = self
            .create_labelled_session(
                &label(&name),
                working_dir,
                name.clone(),
                session_type,
                goose_mode,
            )
            .await?;
        self.update(&session.id)
            .user_provided_name(name)
            .apply()
            .await?;
        self.get_session(&session.id, false).await
    }

    pub(crate) async fn create_subagent_session(
        &self,
        parent_session_id: &str,
        working_dir: PathBuf,
        name: String,
        goose_mode: GooseMode,
    ) -> Result<Session> {
        let parent_label = match self.get_session(parent_session_id, false).await {
            Ok(parent) if parent.user_set_name => label(&parent.name),
            _ => UNNAMED.to_string(),
        };
        self.create_labelled_session(
            &format!("{parent_label}-sub"),
            working_dir,
            name,
            SessionType::SubAgent,
            goose_mode,
        )
        .await
    }

    async fn create_labelled_session(
        &self,
        label: &str,
        working_dir: PathBuf,
        name: String,
        session_type: SessionType,
        goose_mode: GooseMode,
    ) -> Result<Session> {
        let stamp = format!("{label}-{}", Local::now().format("%m%d-%H%M"));
        let mut id = stamp.clone();
        let mut repeat = 0;
        loop {
            let created = self
                .create_session_with_id(
                    &id,
                    working_dir.clone(),
                    name.clone(),
                    session_type,
                    goose_mode,
                )
                .await;
            match created {
                Err(error) if error.is::<SessionCreationError>() => {
                    repeat += 1;
                    id = format!("{stamp}_{repeat}");
                }
                created => return created,
            }
        }
    }
}

fn label(name: &str) -> String {
    let label = name
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
        .chars()
        .take(MAX_LABEL_CHARS)
        .collect::<String>();
    match label.trim_end_matches('-') {
        "" => UNNAMED.to_string(),
        label => label.to_string(),
    }
}
