//! Main-window ordinary-account reference workflow. Paths enter inspection as
//! bounded literal data; Save accepts only a retained one-use review ID.
use crate::setup_review::slot::Slot;
use sde_coordination::project_references::store::{
    native::{self, configuration, setup::selection::Choice},
    persistence::SaveOutcome,
    preferences,
};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};
use tauri::Manager;

pub type Reviews = Mutex<Slot<Choice>>;
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Binding {
    project_id: String,
    path: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Draft {
    workspace: String,
    projects: Vec<Binding>,
    revision: u64,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Current {
    revision: u64,
    workspace: String,
    projects: Vec<Binding>,
    configured_projects: Vec<String>,
    source: &'static str,
    fingerprint: Option<String>,
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectView {
    id: String,
    path: PathBuf,
    state: &'static str,
    working_folder: bool,
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewView {
    review_id: String,
    workspace: PathBuf,
    projects: Vec<ProjectView>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Saved {
    outcome: &'static str,
    fingerprint: Option<String>,
    current: Option<Current>,
    checks: Vec<ProjectView>,
    check_complete: bool,
}
fn main_window<R: tauri::Runtime>(window: &tauri::WebviewWindow<R>) -> Result<(), String> {
    if window.label() == "main" {
        Ok(())
    } else {
        Err("Use the main SDE window to review project locations.".into())
    }
}
fn fingerprint(state: &preferences::State) -> Result<Option<String>, String> {
    match state {
        preferences::State::NotSaved => Ok(None),
        preferences::State::Saved(snapshot) => Ok(Some(snapshot.fingerprint().into())),
        preferences::State::Unavailable(sde_coordination::project_references::store::Unavailable::NormalUserRequired) => Err("Open SDE from your normal desktop account without administrator privileges to review locations.".into()),
        preferences::State::Unavailable(_) => Err("SDE could not read your saved locations. Keep the current findings and create a support report.".into()),
    }
}
fn current(backend: &Path) -> Result<Current, String> {
    let before = native::observe();
    let original = fingerprint(&before)?;
    let storage = native::review().map_err(|_| "SDE could not review your saved locations. Open SDE without administrator privileges and check access to your account data.")?;
    let configuration = configuration::capture(backend)?;
    let (workspace, projects, source) = match &before {
        preferences::State::Saved(snapshot) => (
            snapshot.references().workspace().to_string(),
            snapshot
                .references()
                .projects()
                .iter()
                .map(|p| Binding {
                    project_id: p.project_id().into(),
                    path: p.path().into(),
                })
                .collect(),
            "saved",
        ),
        preferences::State::NotSaved => (
            native::legacy_setup_default()
                .map_err(|e| e.to_string())?
                .to_str()
                .ok_or("SDE could not display the proposed workspace.")?
                .into(),
            Vec::new(),
            "default",
        ),
        _ => unreachable!(),
    };
    configuration.recheck()?;
    if fingerprint(&native::observe())? != original {
        return Err("Your location choice changed. Review the current choice again.".into());
    }
    Ok(Current {
        revision: storage.next_revision(),
        workspace,
        projects,
        configured_projects: configuration
            .projects()
            .iter()
            .map(|p| p.id().into())
            .collect(),
        source,
        fingerprint: original,
    })
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WorkingFolder {
    schema: u32,
    status: String,
    reason: String,
    root: Option<PathBuf>,
}
fn working_folder(backend: &Path, path: &Path) -> Option<PathBuf> {
    #[cfg(windows)]
    let mut command = crate::process::script(
        backend,
        "chocolatey/tools/Inspect-SkyviewProjectLocation.ps1",
    );
    #[cfg(windows)]
    command.arg("-Path").arg(path);
    #[cfg(not(windows))]
    let command = {
        let mut command = std::process::Command::new("/usr/bin/python3");
        command
            .arg(backend.join("linux/lib/project_location.py"))
            .arg("--json")
            .arg(path);
        command
    };
    // Fixed read-only diagnostic helper: existing inner Git bound is six seconds
    // and 32KiB. Never use this timeout/output runner for changing workers.
    let bytes = crate::updates::output(command, b"", Duration::from_secs(20)).ok()?;
    if bytes.len() > 32768 {
        return None;
    }
    let result: WorkingFolder = serde_json::from_slice(&bytes).ok()?;
    if result.schema == 1 && result.status == "verified" && result.reason == "verified" {
        result.root
    } else {
        None
    }
}
fn checks(backend: &Path, choice: &Choice) -> Vec<ProjectView> {
    choice
        .projects()
        .iter()
        .map(|project| {
            let state = if project.state() == native::setup::DestinationState::Existing {
                "existing"
            } else {
                "absent"
            };
            let verified = state == "existing"
                && working_folder(backend, project.path())
                    .is_some_and(|root| choice.matches_working_root(project.id(), &root));
            ProjectView {
                id: project.id().into(),
                path: project.path().into(),
                state,
                working_folder: verified,
            }
        })
        .collect()
}
fn follow_up(backend: &Path, expected: Option<&str>) -> (Vec<ProjectView>, bool) {
    let Some(expected) = expected else {
        return (Vec::new(), false);
    };
    let Ok(config) = configuration::capture(backend) else {
        return (Vec::new(), false);
    };
    let ids: Vec<&str> = config.projects().iter().map(|p| p.id()).collect();
    let Ok(review) = native::setup::review(&ids) else {
        return (Vec::new(), false);
    };
    let checked: Vec<ProjectView> = review
        .projects()
        .iter()
        .map(|p| {
            let exists = p.state() == native::setup::DestinationState::Existing;
            ProjectView {
                id: p.id().into(),
                path: p.path().into(),
                state: if exists { "existing" } else { "absent" },
                working_folder: exists
                    && working_folder(backend, p.path())
                        .is_some_and(|root| p.matches_working_root(&root)),
            }
        })
        .collect();
    let complete = checked
        .iter()
        .all(|p| p.state == "absent" || p.working_folder)
        && review.recheck().is_ok()
        && config.recheck().is_ok()
        && fingerprint(&native::observe()).ok().flatten().as_deref() == Some(expected);
    (checked, complete)
}
#[tauri::command]
pub async fn inspect_project_locations<R: tauri::Runtime>(
    window: tauri::WebviewWindow<R>,
) -> Result<Saved, String> {
    main_window(&window)?;
    let app = window.app_handle().clone();
    let guard = app.state::<crate::Busy>().enter()?;
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = guard;
        let backend = crate::backend(&app)?;
        let now = current(&backend)?;
        let expected = now.fingerprint.clone();
        let (checks, complete) = follow_up(&backend, expected.as_deref());
        Ok(Saved {
            outcome: "notRequested",
            fingerprint: expected,
            current: Some(now),
            checks,
            check_complete: complete,
        })
    })
    .await
    .map_err(|_| "Location review stopped. Check again.".to_string())?
}
#[tauri::command]
pub async fn review_project_locations<R: tauri::Runtime>(
    window: tauri::WebviewWindow<R>,
    draft: Draft,
) -> Result<ReviewView, String> {
    main_window(&window)?;
    let app = window.app_handle().clone();
    let guard = app.state::<crate::Busy>().enter()?;
    tauri::async_runtime::spawn_blocking(move || {
        let _guard=guard;
        app.state::<Reviews>().lock().map_err(|_|"Location review is unavailable.")?.clear();
        if draft.workspace.len()>4096 || draft.projects.len()>64 || draft.projects.iter().map(|p|p.path.len()+p.project_id.len()).sum::<usize>()>16384 {
            return Err("This location choice is too large. Review the folder paths.".into());
        }
        let platform=if cfg!(windows) {"windows"} else {"linux"};
        let proposed=serde_json::to_vec(&serde_json::json!({"schema":1,"platform":platform,"revision":draft.revision,"workspace":draft.workspace,"projects":draft.projects})).map_err(|_|"SDE could not read this location choice.")?;
        let backend=crate::backend(&app)?;
        let choice=native::setup::selection::inspect(&backend,&proposed).map_err(|e|e.to_string())?;
        let projects=checks(&backend,&choice);
        choice.recheck().map_err(|e|e.to_string())?;
        let mut view=ReviewView {review_id:String::new(),workspace:choice.workspace().into(),projects};
        let review_id=app.state::<Reviews>().lock().map_err(|_|"Location review is unavailable.")?.put("locations",choice);
        view.review_id=review_id;
        Ok(view)
    }).await.map_err(|_|"Location review stopped. Review the choices again.".to_string())?
}
#[tauri::command]
pub fn discard_project_locations<R: tauri::Runtime>(
    window: tauri::WebviewWindow<R>,
    review_id: String,
) -> Result<(), String> {
    main_window(&window)?;
    window
        .state::<Reviews>()
        .lock()
        .map_err(|_| "Location review is unavailable.")?
        .discard(&review_id);
    Ok(())
}
#[tauri::command]
pub async fn save_project_locations<R: tauri::Runtime>(
    window: tauri::WebviewWindow<R>,
    review_id: String,
) -> Result<Saved, String> {
    main_window(&window)?;
    let app = window.app_handle().clone();
    let guard = app.state::<crate::Busy>().enter()?;
    tauri::async_runtime::spawn_blocking(move || {
        let _guard=guard;
        let pending=app.state::<Reviews>().lock().map_err(|_|"Location review is unavailable.")?.take_matching("locations",&review_id)?;
        // Selection changes invalidate an earlier operation approval; no new
        // operation permission, elevation, interruption acknowledgment or repair.
        app.state::<crate::setup_review::Reviews>().lock().map_err(|_|"Setup review is unavailable.")?.clear();
        let backend=crate::backend(&app)?;
        let outcome=pending.save().map_err(|e|e.to_string())?;
        let (outcome,expected)=match outcome {
            SaveOutcome::Committed(snapshot)=>("committed",Some(snapshot.fingerprint().to_string())),
            SaveOutcome::CommittedButObservationUnavailable=>("observationUnavailable",None),
            SaveOutcome::CommitDurabilityUncertain=>("durabilityUncertain",None),
        };
        // Automatic follow-up runs even if the page closes while saving. Current
        // source is authoritative; failed collection stays incomplete, not ready.
        let now=current(&backend).ok();
        let (checked,complete)=if now.as_ref().is_some_and(|now|now.fingerprint==expected) { follow_up(&backend,expected.as_deref()) } else {(Vec::new(),false)};
        Ok(Saved {outcome,fingerprint:expected,current:now,checks:checked,check_complete:complete})
    }).await.map_err(|_|"SDE could not confirm that Save finished. Check the current saved choice before reviewing again; do not repeat Save automatically.".to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn location_commands_enforce_real_main_window_permissions_and_strict_save_inputs() {
        let app = tauri::test::mock_builder()
            .manage(crate::Busy::default())
            .manage(Reviews::default())
            .manage(crate::setup_review::Reviews::default())
            .invoke_handler(tauri::generate_handler![
                inspect_project_locations,
                review_project_locations,
                save_project_locations,
                discard_project_locations
            ])
            .build(tauri::generate_context!())
            .unwrap();
        for label in ["main", "untrusted-location-window"] {
            let webview = tauri::WebviewWindowBuilder::new(&app, label, Default::default())
                .build()
                .unwrap();
            for command in [
                "inspect_project_locations",
                "review_project_locations",
                "save_project_locations",
                "discard_project_locations",
            ] {
                if command == "inspect_project_locations" && label == "main" {
                    continue;
                }
                let body = if command == "review_project_locations" {
                    serde_json::json!({"draft":{"workspace":false}})
                } else {
                    serde_json::json!({"reviewId":false})
                };
                let response = tauri::test::get_ipc_response(
                    &webview,
                    tauri::webview::InvokeRequest {
                        cmd: command.into(),
                        callback: tauri::ipc::CallbackFn(0),
                        error: tauri::ipc::CallbackFn(1),
                        url: if cfg!(windows) {
                            "http://tauri.localhost"
                        } else {
                            "tauri://localhost"
                        }
                        .parse()
                        .unwrap(),
                        body: tauri::ipc::InvokeBody::Json(body),
                        headers: Default::default(),
                        invoke_key: tauri::test::INVOKE_KEY.into(),
                    },
                )
                .expect_err("No invalid input or foreign window may reach storage")
                .to_string();
                if label == "main" {
                    assert!(response.contains("invalid args"), "{response}");
                } else {
                    assert!(response.contains("not allowed"), "{response}");
                }
            }
        }
        println!("SDE_PROJECT_LOCATION_IPC_GATES_OK: main reaches strict decoding; foreign windows denied; no reference writes");
    }
    #[test]
    fn location_draft_rejects_unknown_fields_and_wrong_data_types() {
        for body in [
            r#"{"workspace":"/tmp/a","projects":[],"revision":1,"root":"/tmp/override"}"#,
            r#"{"workspace":"/tmp/a","projects":[{"projectId":"Course","path":"/tmp/a","command":"git"}],"revision":1}"#,
            r#"{"workspace":"/tmp/a","projects":[],"revision":"1"}"#,
        ] {
            assert!(serde_json::from_str::<Draft>(body).is_err());
        }
    }
}
