//! A one-use main-window reference-context ticket, never an execution permit.
//! Normal confirmation, native safety, journaling and OS authorization remain
//! mandatory. Saved locations still cannot enter the legacy modifying path.
use sde_coordination::project_references::store::{
    native::{self, configuration, legacy, setup},
    preferences,
};
use serde::Serialize;
use std::sync::Mutex;
use tauri::Manager;

pub(crate) mod slot;
use slot::Slot;
pub struct Context {
    reference: Reference,
    configuration: configuration::Snapshot,
    profile_input: Vec<u8>,
}
enum Reference {
    Legacy(legacy::Review),
    Saved(Option<setup::Review>),
}
impl Reference {
    fn recheck(&self) -> Result<(), String> {
        match self {
            Self::Legacy(review) => review.recheck(),
            Self::Saved(Some(review)) => review.recheck().map_err(|error| error.to_string()),
            Self::Saved(None) => Err("Project setup stopped. Keep the current findings and save a support report before starting another change.".into()),
        }
    }
    fn workspace(&self) -> Result<&std::path::Path, String> {
        match self {
            Self::Legacy(review) => Ok(review.workspace()),
            Self::Saved(Some(review)) => Ok(review.workspace()),
            Self::Saved(None) => Err("Project setup could not be confirmed.".into()),
        }
    }
}
impl Context {
    pub fn profile_input(&self) -> Vec<u8> {
        if self.uses_saved_locations() {
            Vec::new()
        } else {
            self.profile_input.clone()
        }
    }
    pub fn uses_saved_locations(&self) -> bool {
        matches!(self.reference, Reference::Saved(_))
    }
    pub fn provision_saved_projects(&mut self) -> Result<(), String> {
        self.recheck()?;
        if let Reference::Saved(review) = &mut self.reference {
            let current = review
                .take()
                .ok_or("Project setup could not be confirmed.")?;
            let advanced =
                setup::staging::execution::provision_projects(current, &self.configuration)
                    .map_err(|error| error.to_string())?;
            *review = Some(advanced);
        }
        self.recheck()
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
    projects: Vec<ReviewedProject>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ReviewedProject {
    id: String,
    path: std::path::PathBuf,
    state: &'static str,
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
        let configuration = configuration::capture(&crate::backend(&app)?)?;
        let reference = match native::observe() {
            preferences::State::NotSaved => Reference::Legacy(legacy::review()?),
            preferences::State::Saved(snapshot) => {
                let ids: Vec<&str> = configuration.projects().iter().map(|project| project.id()).collect();
                let reviewed = setup::review(&ids).map_err(|error| error.to_string())?;
                if reviewed.reference_fingerprint() != Some(snapshot.fingerprint()) {
                    return Err("Your workspace choice changed during review. Review setup again.".into());
                }
                Reference::Saved(Some(reviewed))
            }
            preferences::State::Unavailable(_) => return Err("SDE could not read your saved project locations. Save a support report before trying again.".into()),
        };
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
            .workspace()?
            .to_str()
            .ok_or("SDE could not display the workspace location.")?
            .to_string();
        let projects = match &context.reference {
            Reference::Saved(Some(review)) => review.projects().iter().map(|project| {
                Ok(ReviewedProject {
                    id: project.id().into(),
                    path: project.path().into(),
                    state: match project.state() {
                        setup::DestinationState::Existing => "existing",
                        setup::DestinationState::Absent => "absent",
                    },
                })
            }).collect::<Result<Vec<_>, String>>()?,
            _ => Vec::new(),
        };
        let review_id = state
            .lock()
            .map_err(|_| "Setup review is unavailable. Close and reopen SDE.".to_string())?
            .put(operation.name(), context);
        Ok(Ticket {
            review_id,
            workspace,
            project_count,
            projects,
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
