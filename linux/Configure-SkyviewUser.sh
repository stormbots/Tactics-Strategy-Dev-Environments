#!/usr/bin/env bash
set -Eeuo pipefail
FROZEN_PROJECTS=false
PROFILE_ONLY=false
if [[ "$#" -eq 1 && "$1" == --frozen-projects ]]; then
  FROZEN_PROJECTS=true
elif [[ "$#" -eq 1 && "$1" == --profile-only ]]; then
  PROFILE_ONLY=true
elif [[ "$#" -ne 0 ]]; then
  printf '%s\n' 'Usage: Configure-SkyviewUser.sh [--frozen-projects | --profile-only]' >&2
  exit 64
fi
SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=lib/coordination.sh
if [[ -f "$SCRIPT_DIR/lib/coordination.sh" ]]; then
  source "$SCRIPT_DIR/lib/coordination.sh"
else
  # shellcheck source=/usr/local/lib/skyview-student-dev/coordination.sh
  source /usr/local/lib/skyview-student-dev/coordination.sh
fi
skyview_coordinate operation "$@"
# shellcheck source=lib/common.sh
source "$SCRIPT_DIR/lib/common.sh"
[[ "$(id -u)" -ne 0 ]] || die "User configuration must not run as root."
TARGET_USER="$(id -un)"
TARGET_HOME="$HOME"
PROJECT_REFERENCES="$SCRIPT_DIR/lib/project_references.py"
[[ -f "$PROJECT_REFERENCES" ]] || PROJECT_REFERENCES="$SKYVIEW_LIB/project_references.py"
PROJECT_ROOT=""
if [[ "$PROFILE_ONLY" != true ]]; then
  PROJECT_ROOT="$(/usr/bin/python3 "$PROJECT_REFERENCES" --setup-default)"
fi
check_default_workspace() {
  local current
  current="$(/usr/bin/python3 "$PROJECT_REFERENCES" --setup-default)" || return "$?"
  if [[ "$current" != "$PROJECT_ROOT" ]]; then
    printf '%s\n' 'SKYVIEW_EVENT|error|profile|Your workspace choice changed during setup. This step stopped before another project change. Return to SDE and check again.' >&2
    return 75
  fi
}
PROJECT_ROWS=""
if [[ "$FROZEN_PROJECTS" == true ]]; then
  PROFILE_PROJECTS="$SCRIPT_DIR/lib/profile_projects.py"
  [[ -f "$PROFILE_PROJECTS" ]] || PROFILE_PROJECTS="$SKYVIEW_LIB/profile_projects.py"
  PROJECT_ROWS="$(/usr/bin/python3 "$PROFILE_PROJECTS" --frozen)"
fi
if [[ "$PROFILE_ONLY" == true ]]; then
  event progress 82 "Checking your editor setup"
else
  event progress 82 "Configuring your development workspace"
fi
if [[ "$PROFILE_ONLY" != true ]]; then
  log "Creating development workspace..."
  check_default_workspace
  mkdir -p "$PROJECT_ROOT"
fi

log "Preserving your Git preferences, including choices left unset."

log "Your VSCodium preferences are preserved, including an empty file or the choice to use defaults."

if [[ "$PROFILE_ONLY" != true ]]; then check_default_workspace; fi
install_codium_extensions_for_user "$TARGET_USER" "$TARGET_HOME" "$SCRIPT_DIR/extensions.txt"

provision_repository() {
  local name="$1" url="$2" branch="$3" dest
  [[ "$name" =~ ^[a-zA-Z0-9_-][a-zA-Z0-9._-]*$ && "$name" != ".." ]] || die "Invalid repository folder: $name"
  [[ "$url" == https://* || "$url" == git@* ]] || die "Unsupported repository URL for $name"
  dest="$PROJECT_ROOT/$name"
  if [[ -d "$dest/.git" ]]; then
    log "Repository already present: $name"
  elif [[ -e "$dest" ]]; then
    warn "Skipping repository $name because $dest exists but is not a Git repository."
  else
    check_default_workspace
    if [[ -n "$branch" ]]; then
      GIT_TERMINAL_PROMPT=0 git clone --branch "$branch" -- "$url" "$dest" < /dev/null
    else
      GIT_TERMINAL_PROMPT=0 git clone -- "$url" "$dest" < /dev/null
    fi
  fi
}
if [[ "$PROFILE_ONLY" == true ]]; then
  log "Project setup is handled separately by the reviewed native operation."
elif [[ "$FROZEN_PROJECTS" == true ]]; then
  log "Provisioning the reviewed project list..."
  if [[ -n "$PROJECT_ROWS" ]]; then
    while IFS='|' read -r name encoded_url encoded_branch; do
      url="$(printf '%s' "$encoded_url" | /usr/bin/base64 --decode)"
      branch="$(printf '%s' "$encoded_branch" | /usr/bin/base64 --decode)"
      provision_repository "$name" "$url" "$branch"
    done <<< "$PROJECT_ROWS"
  fi
else
  log "Provisioning optional repositories from repositories.csv..."
  REPO_FILE="$SKYVIEW_ETC/repositories.csv"
  [[ -f "$REPO_FILE" ]] || REPO_FILE="$SCRIPT_DIR/repositories.csv"
  if [[ -f "$REPO_FILE" ]]; then
    tail -n +2 "$REPO_FILE" | while IFS=, read -r name url branch enabled; do
      name="${name%$'\r'}"; url="${url%$'\r'}"; branch="${branch%$'\r'}"; enabled="${enabled%$'\r'}"
      [[ -z "$name" || -z "$url" ]] && continue
      case "${enabled,,}" in
        1|true|yes|y) provision_repository "$name" "$url" "$branch" ;;
      esac
    done
  fi
fi

if [[ "$PROFILE_ONLY" == true ]]; then
  event progress 94 "Editor setup finished; project checks are next"
else
  event progress 94 "User configuration complete"
fi
