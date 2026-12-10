#!/usr/bin/env bash
set -Eeuo pipefail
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
PROJECT_ROOT="$(/usr/bin/python3 "$PROJECT_REFERENCES" --setup-default)"
check_default_workspace() {
  local current
  current="$(/usr/bin/python3 "$PROJECT_REFERENCES" --setup-default)" || return "$?"
  if [[ "$current" != "$PROJECT_ROOT" ]]; then
    printf '%s\n' 'SKYVIEW_EVENT|error|profile|Your workspace choice changed during setup. This step stopped before another project change. Return to SDE and check again.' >&2
    return 75
  fi
}
event progress 82 "Configuring your development workspace"
log "Creating development workspace..."
check_default_workspace
mkdir -p "$PROJECT_ROOT"

log "Preserving your Git preferences, including choices left unset."

log "Your VSCodium preferences are preserved, including an empty file or the choice to use defaults."

check_default_workspace
install_codium_extensions_for_user "$TARGET_USER" "$TARGET_HOME" "$SCRIPT_DIR/extensions.txt"

log "Provisioning optional repositories from repositories.csv..."
REPO_FILE="$SKYVIEW_ETC/repositories.csv"
[[ -f "$REPO_FILE" ]] || REPO_FILE="$SCRIPT_DIR/repositories.csv"
if [[ -f "$REPO_FILE" ]]; then
  tail -n +2 "$REPO_FILE" | while IFS=, read -r name url branch enabled; do
    name="${name//\r/}"; url="${url//\r/}"; branch="${branch//\r/}"; enabled="${enabled//\r/}"
    [[ -z "$name" || -z "$url" ]] && continue
    case "${enabled,,}" in
      1|true|yes|y)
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
            GIT_TERMINAL_PROMPT=0 git clone --branch "$branch" -- "$url" "$dest"
          else
            GIT_TERMINAL_PROMPT=0 git clone -- "$url" "$dest"
          fi
        fi
        ;;
    esac
  done
fi

event progress 94 "User configuration complete"
