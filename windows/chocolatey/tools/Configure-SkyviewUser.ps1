param([switch]$FrozenProjects)
$useFrozenProjectInput=$FrozenProjects.IsPresent
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'Coordination.ps1')
try {
Invoke-SkyviewCoordinated -Action {
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false)
$OutputEncoding = [Console]::OutputEncoding
$ErrorActionPreference = 'Stop'
function Event($Type,$Key,$Message) { Write-Host ("SKYVIEW_EVENT|{0}|{1}|{2}" -f $Type,$Key,($Message -replace '[\r\n]',' ')) }
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Run profile configuration without elevation.' }
$env:Path = [Environment]::GetEnvironmentVariable('Path','Machine') + ';' + [Environment]::GetEnvironmentVariable('Path','User')
. (Join-Path $PSScriptRoot 'ProjectReferences.ps1')
$workspace=Get-SkyviewLegacySetupWorkspace
$reviewedProjectRows=@()
if ($useFrozenProjectInput) {
    . (Join-Path $PSScriptRoot 'ProfileProjects.ps1')
    $reviewedProjectRows=@(Read-SkyviewProfileInput)
}
Event progress 82 'Configuring your workspace and editor'
New-Item -ItemType Directory -Path $workspace -Force | Out-Null
Event phase git 'Your Git preferences are preserved, including choices left unset.'
$explorer = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'
if (-not (Test-Path $explorer)) { New-Item $explorer -Force | Out-Null }
Set-ItemProperty $explorer -Name HideFileExt -Type DWord -Value 0
$codium = 'C:\Program Files\VSCodium\bin\codium.cmd'
if (-not (Test-Path $codium)) { $codium = (Get-Command codium -ErrorAction Stop).Source }
. (Join-Path $PSScriptRoot 'EditorExtensions.ps1')
$null=Get-SkyviewLegacySetupWorkspace -ExpectedRoot $workspace
Install-SkyviewMissingEditorExtensions -Codium $codium -ListPath (Join-Path $PSScriptRoot 'extensions.txt')
Event phase settings 'Your VSCodium preferences are preserved, including an empty file or the choice to use defaults.'
if ($useFrozenProjectInput) {
    & (Join-Path $PSScriptRoot 'Setup-SkyviewRepositories.ps1') -ReviewedProjects $reviewedProjectRows -Root $workspace
} else {
    $config = 'C:\ProgramData\SkyviewRobotics\repositories.csv'
    if (-not (Test-Path $config)) { $config = Join-Path $PSScriptRoot 'repositories.csv' }
    & (Join-Path $PSScriptRoot 'Setup-SkyviewRepositories.ps1') -Config $config -Root $workspace
}
Event progress 94 'Your workspace is configured'

}
} catch {
    if ($_.Exception.Message -eq 'SKYVIEW_DEFERRED') {
        Write-Host 'SKYVIEW_EVENT|warning|deferred|SDE is busy. Maintenance will retry at its next scheduled invocation.'
        exit 75
    }
    throw
}
