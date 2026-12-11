param(
    [string]$Config = 'C:\ProgramData\SkyviewRobotics\repositories.csv',
    [string]$Root,
    [object[]]$ReviewedProjects
)
$requestedRepositoryWorkspace=$Root
$reviewedProjectListProvided=$PSBoundParameters.ContainsKey('ReviewedProjects')
$requestedReviewedProjects=$ReviewedProjects
. (Join-Path $PSScriptRoot 'Coordination.ps1')
try {
Invoke-SkyviewCoordinated -Action {


$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'ProjectReferences.ps1')
$repositoryWorkspace=Get-SkyviewLegacySetupWorkspace -ExpectedRoot $requestedRepositoryWorkspace
if ($reviewedProjectListProvided) {
    . (Join-Path $PSScriptRoot 'ProfileProjects.ps1')
    $Repos=@(ConvertTo-SkyviewProfileRows -Items $requestedReviewedProjects)
} else {
    if (-not (Test-Path $Config)) { throw "Repository configuration not found: $Config" }
    $Repos = Import-Csv $Config
}
New-Item -ItemType Directory -Path $repositoryWorkspace -Force | Out-Null

if (-not $Repos) {
    if ($reviewedProjectListProvided) {
        Write-Host 'The reviewed list contains no projects.'
    } else {
        Write-Host 'No repositories are configured yet.'
        Write-Host "Edit $Config and add rows with Name,Url,Folder."
    }
    return
}

foreach ($Repo in $Repos) {
    if (-not $Repo.Url) { continue }
    $Folder = if ($reviewedProjectListProvided) { $Repo.projectId } elseif ($Repo.Folder) { $Repo.Folder } elseif ($Repo.Name) { $Repo.Name } else { [IO.Path]::GetFileNameWithoutExtension($Repo.Url) }
    $label=if ($reviewedProjectListProvided) { $Repo.projectId } else { $Repo.Name }
    if ($Folder -notmatch '^[a-zA-Z0-9_-][a-zA-Z0-9._-]*$' -or $Folder -eq '..') { throw "Invalid repository folder: $Folder" }
    if ($Repo.Url -notmatch '^(https://|git@)') { throw 'Unsupported repository URL.' }
    $Destination = Join-Path $repositoryWorkspace $Folder
    if ((Test-Path $Destination) -and -not (Test-Path (Join-Path $Destination '.git'))) {
        Write-Warning "Existing folder preserved: $Destination"
        continue
    }

    if (Test-Path (Join-Path $Destination '.git')) {
        Write-Host "${label}: already cloned at $Destination"
        continue
    }

    $null=Get-SkyviewLegacySetupWorkspace -ExpectedRoot $repositoryWorkspace
    Write-Host "Cloning $label -> $Destination"
    $env:GIT_TERMINAL_PROMPT = '0'
    git clone -- $Repo.Url $Destination
    if ($LASTEXITCODE -ne 0) {
        Write-Warning "Clone failed for $label. Authentication may be required; GitHub authentication policy is intentionally not configured by this package."
    }
}

}
} catch {
    if ($_.Exception.Message -eq 'SKYVIEW_DEFERRED') {
        Write-Host 'SKYVIEW_EVENT|warning|deferred|SDE is busy. Please retry later.'
        exit 75
    }
    throw
}
