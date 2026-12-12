#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#[cfg(windows)]
mod desktop_icon;
#[cfg(windows)]
mod elevation_windows;
#[cfg(any(windows, target_os = "linux"))]
mod editor_location;
mod launch_outcome;
mod journal;
mod preflight;
mod setup_review;
mod project_locations;
mod process;
mod streaming;
mod protocol;
mod recovery_acknowledgment;
mod recovery_context;
mod recovery_history;
mod recovery_diagnostics;
mod history_views;
mod recovery_reports;
mod recovery_preflight;
mod recovery_state;
mod recovery_summary;
mod recovery_user;
mod schedule;
mod support;
mod updates;
mod user_journal_store;
#[cfg(test)]
mod test_processes;
use serde::{Deserialize, Serialize};
use std::{
    io::Write,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
use tauri::{Emitter, Manager};

#[derive(Clone, Default)]
struct Busy(Arc<AtomicBool>);
struct Guard(Busy);
impl Busy {
    fn enter(&self) -> Result<Guard, String> {
        if self.0.swap(true, Ordering::SeqCst) {
            Err("Another operation is already running.".into())
        } else {
            Ok(Guard(self.clone()))
        }
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        self.0 .0.store(false, Ordering::SeqCst);
    }
}
#[derive(Clone, Copy, Deserialize, Serialize, Debug)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Operation {
    Install,
    Repair,
    Validate,
    Update,
}
impl Operation {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Install => "install",
            Self::Repair => "repair",
            Self::Validate => "validate",
            Self::Update => "update",
        }
    }
}
#[derive(Serialize)]
struct Platform {
    label: String,
    supported: bool,
}
#[derive(Serialize)]
struct Report {
    code: i32,
    success: bool,
    lines: Vec<String>,
    log_path: String,
    platform: Platform,
    validation_collected_at: Option<u64>,
    mutation_outcome: &'static str,
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Line {
    run_id: String,
    line: String,
}

fn linux_platform(release: &str, arch: &str) -> Platform {
    let value = |key: &str| {
        release
            .lines()
            .find_map(|s| {
                s.strip_prefix(&format!("{key}="))
                    .map(|v| v.trim_matches('"'))
            })
            .unwrap_or("")
    };
    Platform {
        label: format!("{} · {}", value("PRETTY_NAME"), arch),
        supported: value("ID") == "linuxmint"
            && value("VERSION_ID").starts_with("22")
            && value("UBUNTU_CODENAME") == "noble"
            && arch == "x86_64",
    }
}
fn platform() -> Platform {
    #[cfg(windows)]
    {
        let mut cmd = std::process::Command::new(
            r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe",
        );
        cmd.args(["-NoProfile","-NonInteractive","-Command","(Get-ItemProperty 'HKLM:\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion').CurrentBuildNumber"]);
        let build = process::hidden(&mut cmd)
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .and_then(|s| s.trim().parse::<u32>().ok())
            .unwrap_or(0);
        Platform {
            label: format!(
                "Windows {} · x64 (build {build})",
                if build >= 22000 { "11" } else { "10" }
            ),
            supported: build >= 22000 && std::env::consts::ARCH == "x86_64",
        }
    }
    #[cfg(not(windows))]
    {
        linux_platform(
            &std::fs::read_to_string("/etc/os-release").unwrap_or_default(),
            std::env::consts::ARCH,
        )
    }
}
fn backend<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Result<PathBuf, String> {
    if cfg!(debug_assertions) {
        return std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent().and_then(std::path::Path::parent)
            .map(std::path::Path::to_path_buf)
            .ok_or_else(|| "SDE could not locate its bundled setup files.".to_string());
    }
    app.path()
        .resource_dir()
        .map(|p| p.join("backend"))
        .map_err(|e| e.to_string())
}
fn validation(root: &std::path::Path, check_updates: bool) -> std::process::Command {
    #[cfg(windows)]
    let mut c = process::script(root, "chocolatey/tools/Test-SkyviewStudentDev.ps1");
    #[cfg(not(windows))]
    let mut c = process::script(root, "Validate-SkyviewStudentDev.sh");
    if check_updates {
        #[cfg(windows)]
        c.arg("-CheckUpdates");
        #[cfg(not(windows))]
        c.arg("--check-updates");
    }
    c
}
fn run(
    app: tauri::AppHandle,
    op: Operation,
    run_id: String,
    check_updates: bool,
    acknowledged_uncertainty: bool,
    mut setup_context: Option<setup_review::Context>,
) -> Result<Report, String> {
    if uuid::Uuid::parse_str(&run_id).is_err() {
        return Err("Invalid operation identifier.".into());
    }
    let root = backend(&app)?;
    let platform = platform();
    if !matches!(op, Operation::Validate) && !platform.supported {
        return Err("Provisioning supports Windows 11 x64 and Linux Mint Cinnamon 22.x amd64. Validation is still available.".into());
    }
    let logs = app.path().app_log_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&logs).map_err(|e| e.to_string())?;
    let log = logs.join(format!("{}-{run_id}.log", op.name()));
    let mut file = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&log)
        .map_err(|e| e.to_string())?;
    let mut journal: Option<journal::Active> = None;
    let mut proven_not_started = false;
    let mut lines: Vec<String> = Vec::new();
    let mut validation_collected_at = None;
    let mut context_changed = false;
    let mut emit = |line: String| {
        let line = protocol::redact(&line);
        validation_collected_at = protocol::validation_time(
            validation_collected_at,
            &line,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|time| time.as_secs())
                .unwrap_or_default(),
        );
        let _ = writeln!(file, "{line}");
        let _ = file.flush();
        let _ = app.emit(
            "skyview-line",
            Line {
                run_id: run_id.clone(),
                line: line.clone(),
            },
        );
        // Validation and structured diagnostics are retained; ordinary output has
        // a bounded in-memory tail while the complete sanitized log stays on disk.
        if lines.len() >= 4000 {
            if let Some(n) = lines.iter().position(|s| protocol::parse(s).is_none()) {
                lines.remove(n);
            }
        }
        lines.push(line);
    };
    let result = (|| -> Result<i32, String> {
        #[cfg(any(windows, target_os = "linux"))]
        if !matches!(op, Operation::Validate) && !setup_context.as_ref().is_some_and(|context| context.uses_saved_locations()) {
            if let Err(error) = sde_coordination::project_references::store::native::legacy_setup_default() {
                proven_not_started = true;
                emit(format!("SKYVIEW_EVENT|error|profile|{error}"));
                return Ok(75);
            }
        }
        if !matches!(op, Operation::Validate) {
            let checked = setup_context.as_ref()
                .ok_or_else(|| "Review setup again before starting this change.".to_string())
                .and_then(|context| context.recheck());
            if let Err(error) = checked {
                proven_not_started = true;
                emit(format!("SKYVIEW_EVENT|error|profile|{error}"));
                return Ok(75);
            }
        }
        if matches!(op, Operation::Install | Operation::Update)
            && !preflight::before_operation(
                &root,
                op,
                acknowledged_uncertainty,
                &mut emit,
            )
        {
            return Ok(75);
        }
        if !matches!(op, Operation::Validate) {
            if let Some(context) = setup_context.as_ref() {
                if let Err(error) = context.recheck() {
                    proven_not_started = true;
                    emit(format!("SKYVIEW_EVENT|error|profile|{error}"));
                    return Ok(75);
                }
            }
            // Read-only preflight denial above must not replace an earlier
            // incident or create a new recovery/restart requirement.
            journal = Some(journal::Active::begin(&app, &run_id, op, &log)?);
            if let Some(record) = journal.as_mut() {
                record.stage(journal::Stage::System)?;
            }
            emit("SKYVIEW_EVENT|progress|2|Approve administrator privileges to continue".into());
            let code = match process::elevated(
                op.name(),
                &run_id,
                acknowledged_uncertainty,
                &mut emit,
            ) {
                Ok(code) => code,
                Err(error) => {
                    proven_not_started = error.proven_not_started();
                    return Err(error.message().to_string());
                }
            };
            if code != 0 {
                if code == 75 {
                    emit("SKYVIEW_EVENT|warning|deferred|Setup was deferred by current safety checks. Review Recovery findings and Check Again; no completion or acknowledgment is inferred.".into());
                } else if matches!(
                    sde_coordination::status(),
                    sde_coordination::Status::Interrupted
                ) {
                    emit("SKYVIEW_EVENT|error|system|System setup stopped. Review the retained interruption and current safety findings in Recovery, then Check Again.".into());
                } else {
                    emit(format!("SKYVIEW_EVENT|error|system|System setup stopped (exit {code}). Review the last package error in Show details, then retry."));
                }
                return Ok(code);
            }
            // Package work may already have completed. Refusal here keeps its
            // real journal/outcome; it must never claim the whole run not_started.
            if let Some(context) = setup_context.as_ref() {
                if let Err(error) = context.recheck() {
                    emit(format!("SKYVIEW_EVENT|error|profile|{error}"));
                    return Ok(75);
                }
            }
            #[cfg(windows)]
            let mut user = process::script(&root, "chocolatey/tools/Configure-SkyviewUser.ps1");
            #[cfg(not(windows))]
            let mut user = process::script(&root, "Configure-SkyviewUser.sh");
            if let Some(record) = journal.as_mut() {
                record.stage(journal::Stage::Profile)?;
            }
            if setup_context.as_ref().is_some_and(|context| context.uses_saved_locations()) {
                // Profile-only writes no selected workspace/project paths. Native
                // retained context owns all project work after this child exits.
                #[cfg(windows)]
                user.arg("-ProfileOnly");
                #[cfg(not(windows))]
                user.arg("--profile-only");
            } else {
                #[cfg(windows)]
                user.arg("-FrozenProjects");
                #[cfg(not(windows))]
                user.arg("--frozen-projects");
            }
            let input = setup_context.as_ref().ok_or("Setup review is unavailable.")?.profile_input();
            let code = process::stream_input(user, input, &mut emit)?;
            if code != 0 {
                emit(format!("SKYVIEW_EVENT|error|profile|Your editor or workspace could not be configured (exit {code}). Review details and retry."));
                return Ok(code);
            }
            if let Some(context) = setup_context.as_mut() {
                if context.uses_saved_locations() {
                    emit("SKYVIEW_EVENT|progress|94|Preparing your reviewed project folders".into());
                }
                context.provision_saved_projects()?;
            }
        }
        if !matches!(op, Operation::Validate) {
            if let Some(context) = setup_context.as_ref() {
                if let Err(error) = context.recheck() {
                    context_changed = true;
                    emit(format!("SKYVIEW_EVENT|error|profile|{error}"));
                }
            }
        }
        if let Some(record) = journal.as_mut() {
            record.stage(journal::Stage::Validation)?;
        }
        emit("SKYVIEW_EVENT|progress|95|Validating your development environment".into());
        let collected = process::stream(validation(&root, check_updates), &mut emit)?;
        // Fresh findings remain available, but changed scope cannot certify the
        // earlier operation merely because the new configuration validates.
        if context_changed && collected == 0 { Ok(75) } else { Ok(collected) }
    })();
    let code = match result {
        Ok(code) => code,
        Err(message) => {
            emit(format!("SKYVIEW_EVENT|error|operation|{message}"));
            1
        }
    };
    drop(emit);
    let success = protocol::validated_success(code, &lines);
    if success {
        let line = "SKYVIEW_EVENT|progress|100|Development environment ready".to_string();
        let _ = writeln!(file, "{line}");
        let _ = app.emit(
            "skyview-line",
            Line {
                run_id,
                line: line.clone(),
            },
        );
        lines.push(line);
    }
    let mut mutation_outcome = if matches!(op, Operation::Validate) { "not_requested" }
        else if journal.is_none() { "not_started" } else { "uncertain" };
    if let Some(record) = journal {
        if proven_not_started {
            record.not_started()?;
            mutation_outcome = "not_started";
        } else if success
            && validation_collected_at.is_some()
            && matches!(sde_coordination::operation_active(), Ok(false))
            && !matches!(
                sde_coordination::status(),
                sde_coordination::Status::Interrupted
                    | sde_coordination::Status::Unavailable
                    | sde_coordination::Status::Untrusted
                    | sde_coordination::Status::NeedsRepair
            )
        {
            record.complete()?;
            mutation_outcome = "completed";
        }
    }
    Ok(Report {
        code,
        success,
        lines,
        log_path: log.display().to_string(),
        platform,
        validation_collected_at,
        mutation_outcome,
    })
}
#[tauri::command]
fn inspect_operation_incident(app: tauri::AppHandle) -> Result<journal::Observation, String> {
    journal::inspect(&app)
}

#[tauri::command]
fn acknowledge_operation_incident(app: tauri::AppHandle, id: String) -> Result<(), String> {
    if uuid::Uuid::parse_str(&id).is_err() {
        return Err("Invalid operation identifier.".into());
    }
    journal::acknowledge(&app, &id)
}

#[tauri::command]
async fn support_context(app: tauri::AppHandle, include_logs: bool) -> Result<support::Context, String> {
    tauri::async_runtime::spawn_blocking(move || support::context(&app, include_logs))
        .await.map_err(|_| "Support diagnostics task is unavailable.".to_string())?
}

#[tauri::command]
fn save_support_report(app: tauri::AppHandle, html: String) -> Result<Option<String>, String> {
    support::save(&app, &html)
}
#[tauri::command]
async fn inspect_system(
    app: tauri::AppHandle,
    state: tauri::State<'_, Busy>,
) -> Result<Report, String> {
    let guard = state.enter()?;
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = guard;
        run(
            app,
            Operation::Validate,
            uuid::Uuid::new_v4().to_string(),
            false,
            false,
            None,
        )
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn run_operation(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Busy>,
    reviews: tauri::State<'_, setup_review::Reviews>,
    operation: Operation,
    run_id: String,
    check_updates: bool,
    acknowledged_uncertainty: bool,
    setup_review_id: Option<String>,
) -> Result<Report, String> {
    if window.label() != "main" { return Err("Use the main SDE window to start an operation.".into()); }
    let guard = state.enter()?;
    let setup_context = if matches!(operation, Operation::Validate) {
        if setup_review_id.is_some() { return Err("Validation does not use a setup review.".into()); }
        None
    } else { Some(setup_review::take(&reviews, operation, setup_review_id.as_deref())?) };
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = guard;
        run(
            app,
            operation,
            run_id,
            check_updates,
            acknowledged_uncertainty,
            setup_context,
        )
    })
    .await
    .map_err(|e| e.to_string())?
}
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Destination {
    Editor,
    Workspace,
    Logs,
    Maintenance,
    Repository,
    Skyview,
}
#[tauri::command]
async fn inspect_self_update() -> Result<sde_update_trust::observation::Status, String> {
    tauri::async_runtime::spawn_blocking(sde_update_trust::observation::inspect)
        .await
        .map_err(|_| "SDE update status could not be read. Please refresh.".to_string())
}
#[tauri::command]
async fn set_self_update_paused(
    paused: bool,
) -> Result<sde_update_trust::observation::Status, String> {
    tauri::async_runtime::spawn_blocking(move || {
        sde_update_trust::policy::set_paused(paused)?;
        Ok(sde_update_trust::observation::inspect())
    })
    .await
    .map_err(|_| "Could not save the SDE update setting. Refresh and try again.".to_string())?
}
#[tauri::command]
async fn inspect_schedule(app: tauri::AppHandle) -> Result<schedule::Schedule, String> {
    let root = backend(&app)?;
    tauri::async_runtime::spawn_blocking(move || schedule::inspect(&root))
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn open_destination(
    app: tauri::AppHandle,
    destination: Destination,
    selection_id: Option<String>,
) -> Result<(), String> {
    #[cfg(any(windows, target_os = "linux"))]
    if matches!(destination, Destination::Editor) {
        let root = backend(&app)?;
        return tauri::async_runtime::spawn_blocking(move || {
            editor_location::open(&root, selection_id.as_deref())
        })
        .await
        .map_err(|_| "The editor open request could not finish.".to_string())?;
    }
    if selection_id.is_some() {
        return Err("This destination does not accept an editor selection.".into());
    }
    #[cfg(any(windows, target_os = "linux"))]
    if matches!(destination, Destination::Workspace) {
        return tauri::async_runtime::spawn_blocking(move || {
            let reviewed = sde_coordination::project_references::store::native::workspace::review()
                .map_err(|error| error.to_string())?;
            #[cfg(windows)]
            let mut command = std::process::Command::new(r"C:\Windows\explorer.exe");
            #[cfg(target_os = "linux")]
            let mut command = std::process::Command::new("/usr/bin/xdg-open");
            reviewed.recheck().map_err(|error| error.to_string())?;
            process::hidden(command.arg(reviewed.path()))
                .spawn()
                .map_err(|_| {
                    "SDE could not start the file browser. Try opening your workspace again.".to_string()
                })?;
            Ok(())
        })
        .await
        .map_err(|_| "The workspace open request could not finish. Try again.".to_string())?;
    }
    let url = match destination {
        Destination::Repository => {
            Some("https://github.com/stormbots/Tactics-Strategy-Dev-Environments")
        }
        Destination::Skyview => Some("https://skyviewrobotics.com"),
        _ => None,
    };
    if let Some(url) = url {
        #[cfg(windows)]
        let mut command = std::process::Command::new(r"C:\Windows\explorer.exe");
        #[cfg(not(windows))]
        let mut command = std::process::Command::new("/usr/bin/xdg-open");
        crate::process::hidden(command.arg(url))
            .spawn()
            .map_err(|e| e.to_string())?;
        return Ok(());
    }
    let path = match destination {
        Destination::Editor => return Err("Editor discovery is unavailable on this platform.".into()),
        Destination::Workspace => {
            return Err("Workspace opening is unavailable on this platform.".into())
        }
        Destination::Logs => app.path().app_log_dir().map_err(|e| e.to_string())?,
        #[cfg(windows)]
        Destination::Maintenance => PathBuf::from(r"C:\ProgramData\SkyviewRobotics\Logs"),
        #[cfg(not(windows))]
        Destination::Maintenance => PathBuf::from("/var/log/skyview-robotics/student-dev"),
        Destination::Repository | Destination::Skyview => unreachable!(),
    };
    if !path.exists() {
        return Err(
            "This destination is not available yet. Install or repair the environment first."
                .into(),
        );
    }
    #[cfg(windows)]
    let mut cmd = std::process::Command::new(r"C:\Windows\explorer.exe");
    #[cfg(not(windows))]
    let mut cmd = std::process::Command::new("/usr/bin/xdg-open");
    cmd.arg(path);
    process::hidden(&mut cmd)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}
fn main() {
    #[cfg(any(windows, target_os = "linux"))]
    if let Some(result) = sde_coordination::project_references::store::native::cli(
        &std::env::args_os().skip(1).collect::<Vec<_>>(),
    ) {
        match result {
            Ok(response) => {
                println!("{}", response.json);
                std::process::exit(response.exit_code);
            }
            Err(message) => {
                eprintln!("{message}");
                std::process::exit(64);
            }
        }
    }
    let args: Vec<String> = std::env::args().collect();
    #[cfg(windows)]
    if args.get(1).map(String::as_str) == Some("--supervise-windows-maintenance") {
        let native_args: Vec<std::ffi::OsString> = std::env::args_os().skip(2).collect();
        let result = native_args
            .first()
            .ok_or(sde_coordination::manual::Failure::InvalidInvocation)
            .and_then(|script| {
                sde_update_trust::manual_windows::run(std::path::Path::new(script), &native_args[1..])
            });
        let code = match result {
            Ok(code) => code,
            Err(error) => {
                eprintln!(
                    "SKYVIEW_EVENT|error|coordination|{}",
                    serde_json::to_string(&error).unwrap()
                );
                error.exit_code()
            }
        };
        std::process::exit(code);
    }
    #[cfg(target_os = "linux")]
    if args.get(1).map(String::as_str) == Some("--supervise-linux-system") {
        let native_args: Vec<std::ffi::OsString> = std::env::args_os().skip(2).collect();
        let result = native_args
            .first()
            .ok_or(sde_coordination::manual::Failure::InvalidInvocation)
            .and_then(|script| {
                sde_coordination::manual::run(std::path::Path::new(script), &native_args[1..])
            });
        let code = match result {
            Ok(code) => code,
            Err(error) => {
                eprintln!(
                    "SKYVIEW_EVENT|error|coordination|{}",
                    serde_json::to_string(&error).unwrap()
                );
                error.exit_code()
            }
        };
        std::process::exit(code);
    }
    if args.get(1).map(String::as_str) == Some("--privileged") {
        let acknowledgement = args.get(4).map(String::as_str);
        let code = if args.len() == 5
            && matches!(acknowledgement, Some("clean" | "acknowledged"))
        {
            process::helper(
                &args[2],
                &args[3],
                acknowledgement == Some("acknowledged"),
            )
            .unwrap_or_else(|e| {
                eprintln!("{e}");
                1
            })
        } else {
            1
        };
        std::process::exit(code);
    }
    if args.get(1).map(String::as_str) == Some("--coordination-init") && args.len() == 2 {
        match sde_coordination::initialize() {
            Ok(()) => {
                // Existing safe non-GUI mode lets old/new shell wrappers
                // negotiate support without sending an unknown flag to an old
                // app (which would otherwise open a GUI). Not an execution permit.
                #[cfg(target_os = "linux")]
                println!("SDE_LINUX_SYSTEM_SUPERVISOR_V1");
                #[cfg(windows)]
                let _ = writeln!(std::io::stdout(), "SDE_WINDOWS_MAINTENANCE_SUPERVISOR_V1");
                return;
            }
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
    }
    let session = match sde_coordination::session() {
        Ok(lease) => lease,
        Err(e) => {
            let message = if e == sde_coordination::Error::Busy {
                "SDE is being updated. Please reopen it shortly.".to_string()
            } else {
                e.to_string()
            };
            process::coordination_message(&message);
            return;
        }
    };
    let builder = tauri::Builder::default();
    #[cfg(windows)]
    let builder = builder.setup(|app| {
        if let Some(window) = app.get_webview_window("main") {
            desktop_icon::set_taskbar_icon(&window);
        }
        Ok(())
    });
    builder
        .manage(Busy::default())
        .manage(setup_review::Reviews::default())
        .manage(project_locations::Reviews::default())
        .manage(recovery_state::Views::default())
        .manage(history_views::Views::default())
        .manage(updates::Checks::default())
        .manage(session)
        .invoke_handler(tauri::generate_handler![
            inspect_system,
            inspect_schedule,
            inspect_operation_incident,
            acknowledge_operation_incident,
            support_context,
            save_support_report,
            recovery_summary::save_recovery_summary,
            recovery_summary::acknowledge_recovery_incident,
            recovery_summary::acknowledge_user_recovery_incident,
            recovery_summary::inspect_user_recovery_acknowledgment,
            recovery_summary::inspect_recovery_state,
            recovery_summary::list_recovery_reports,
            recovery_summary::list_recovery_incidents,
            recovery_summary::delete_recovery_history_view,
            recovery_summary::read_recovery_report,
            recovery_summary::read_recovery_report_details,
            recovery_summary::export_recovery_report,
            recovery_summary::delete_recovery_report,
            inspect_self_update,
            set_self_update_paused,
            run_operation,
            open_destination,
            updates::check_application,
            updates::check_tools,
            updates::open_release,
            setup_review::prepare_setup_review,
            setup_review::discard_setup_review,
            project_locations::inspect_project_locations,
            project_locations::review_project_locations,
            project_locations::discard_project_locations,
            project_locations::save_project_locations,
            preflight::check_operation_preflight
        ])
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.state::<Busy>().0.load(Ordering::SeqCst) {
                    api.prevent_close();
                    let _ = window.emit("skyview-close-blocked", ());
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("Could not launch Skyview Dev Setup");
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pause_toggle_ipc_is_granted_only_to_the_main_window() {
        // Exercise Tauri's actual generated permissions and production handler.
        // Missing/invalid boolean arguments stop before the fixed policy writer;
        // this test never reads or changes the workstation's pause preference.
        let app = tauri::test::mock_builder()
            .invoke_handler(tauri::generate_handler![set_self_update_paused])
            .build(tauri::generate_context!())
            .expect("Build the application with its real capability context");
        for label in ["main", "untrusted-test-window"] {
            let webview = tauri::WebviewWindowBuilder::new(&app, label, Default::default())
                .build()
                .unwrap();
            for body in [serde_json::json!({}), serde_json::json!({"paused": "true"})] {
                let response = tauri::test::get_ipc_response(
                    &webview,
                    tauri::webview::InvokeRequest {
                        cmd: "set_self_update_paused".into(),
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
                .expect_err("Invalid arguments or an untrusted window must be rejected");
                let message = response.to_string();
                if label == "main" {
                    assert!(message.contains("paused"), "{message}");
                    assert!(!message.contains("not allowed"), "{message}");
                    assert!(message.contains("invalid args"), "{message}");
                } else {
                    assert!(message.contains("not allowed"), "{message}");
                }
            }
        }
        println!("SDE_PAUSE_TOGGLE_IPC_PERMISSIONS_OK: main reaches strict argument decoding; other window denied; no policy writes");
    }
    #[test]
    fn platform_detection() {
        let mint="ID=linuxmint\nVERSION_ID=\"22.2\"\nPRETTY_NAME=\"Linux Mint 22.2\"\nUBUNTU_CODENAME=noble\n";
        assert!(linux_platform(mint, "x86_64").supported);
        assert!(!linux_platform(mint, "aarch64").supported);
        assert!(!linux_platform("ID=ubuntu\nVERSION_ID=22.04", "x86_64").supported);
    }
    #[test]
    fn rejects_unapproved_operations() {
        assert!(serde_json::from_str::<Operation>("\"shell\"").is_err());
        assert!(process::helper("bash", "invalid", false).is_err());
        assert!(serde_json::from_str::<Destination>("\"https://example.com\"").is_err());
        assert!(serde_json::from_str::<Destination>("\"C:\\\\Windows\"").is_err());
    }
    #[test]
    fn operation_lock_recovers() {
        let busy = Busy::default();
        let guard = busy.enter().unwrap();
        assert!(busy.enter().is_err());
        drop(guard);
        assert!(busy.enter().is_ok());
    }
    #[test]
    fn all_modes_deserialize() {
        for op in ["install", "repair", "validate", "update"] {
            assert_eq!(
                serde_json::from_str::<Operation>(&format!("\"{op}\""))
                    .unwrap()
                    .name(),
                op
            );
        }
    }
}
