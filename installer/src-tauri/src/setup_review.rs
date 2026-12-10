//! A one-use main-window reference-context ticket, never an execution permit.
//! Normal confirmation, native safety, journaling and OS authorization remain
//! mandatory. Saved locations still cannot enter the legacy modifying path.
use sde_coordination::project_references::store::native::{configuration, legacy};
use serde::Serialize;
use std::sync::Mutex;
use tauri::Manager;

mod slot;
use slot::Slot;
pub struct Context {
    reference: legacy::Review,
    configuration: configuration::Snapshot,
    profile_input: Vec<u8>,
}
impl Context {
    pub fn profile_input(&self) -> Vec<u8> {
        self.profile_input.clone()
    }
    pub fn recheck(&self) -> Result<(), String> {
        self.reference.recheck()?;
        self.configuration.recheck()?;
        self.reference.recheck()
    }
}
pub type Reviews = Mutex<Slot<Context>>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ticket {
    review_id: String,
    workspace: String,
    project_count: usize,
}

pub fn take(
    state: &Reviews,
    operation: crate::Operation,
    id: Option<&str>,
) -> Result<Context, String> {
    state
        .lock()
        .map_err(|_| "Setup review is unavailable. Close and reopen SDE.".to_string())?
        .take(operation.name(), id)
}

#[tauri::command]
pub async fn prepare_setup_review(
    window: tauri::WebviewWindow,
    operation: crate::Operation,
) -> Result<Ticket, String> {
    if window.label() != "main" || matches!(operation, crate::Operation::Validate) {
        return Err("Setup review is available only for changes in the main window.".into());
    }
    let app = window.app_handle().clone();
    let guard = app.state::<crate::Busy>().enter()?;
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = guard;
        let state = app.state::<Reviews>();
        state
            .lock()
            .map_err(|_| "Setup review is unavailable. Close and reopen SDE.".to_string())?
            .clear();
        let reference = legacy::review()?;
        let configuration = configuration::capture(&crate::backend(&app)?)?;
        let profile_input = sde_coordination::project_references::configuration::profile_input(
            configuration.projects(),
        )
        .map_err(|_| {
            "SDE could not prepare the reviewed project list. Review setup again.".to_string()
        })?;
        let context = Context {
            reference,
            configuration,
            profile_input,
        };
        context.recheck()?;
        let project_count = context.configuration.projects().len();
        let workspace = context
            .reference
            .workspace()
            .to_str()
            .ok_or("SDE could not display the workspace location.")?
            .to_string();
        let review_id = state
            .lock()
            .map_err(|_| "Setup review is unavailable. Close and reopen SDE.".to_string())?
            .put(operation.name(), context);
        Ok(Ticket {
            review_id,
            workspace,
            project_count,
        })
    })
    .await
    .map_err(|_| "Setup review stopped. Review setup again.".to_string())?
}

#[tauri::command]
pub fn discard_setup_review(window: tauri::WebviewWindow, review_id: String) -> Result<(), String> {
    if window.label() != "main" {
        return Err("Use the main SDE window to cancel setup review.".into());
    }
    let state = window.state::<Reviews>();
    state
        .lock()
        .map_err(|_| "Setup review is unavailable. Close and reopen SDE.".to_string())?
        .discard(&review_id);
    Ok(())
}
