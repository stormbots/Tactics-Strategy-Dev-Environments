# Read-only working-folder query. Never an install, Save or project command.
param([Parameter(Mandatory=$true)][string]$Path)
$ErrorActionPreference='Stop'
[Console]::OutputEncoding=New-Object System.Text.UTF8Encoding($false)
$OutputEncoding=[Console]::OutputEncoding
. (Join-Path $PSScriptRoot 'ProjectLocation.ps1')
Get-SkyviewProjectLocation -Path $Path | ConvertTo-Json -Depth 3 -Compress
