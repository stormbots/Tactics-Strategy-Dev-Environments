$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot '../windows/chocolatey/tools/ProfileProjects.ps1')
$fixture=[IO.File]::ReadAllText((Join-Path $PSScriptRoot 'fixtures/profile-project-input.json'),[Text.Encoding]::UTF8) | ConvertFrom-Json
foreach ($case in $fixture.valid) {
    if ($case.platform -cne 'windows') { continue }
    $actual=@(ConvertFrom-SkyviewProfileInput $case.wire)
    if ($actual.Count -ne $case.projects.Count) { throw "Frozen row count differs: $($case.name)" }
    for ($i=0;$i -lt $actual.Count;$i++) {
        if ($actual[$i].projectId -cne $case.projects[$i].projectId -or $actual[$i].url -cne $case.projects[$i].url -or $null -ne $actual[$i].branch) { throw 'Frozen row data differs.' }
    }
}
foreach ($case in $fixture.invalid) {
    $blocked=$false
    try { $null=ConvertFrom-SkyviewProfileInput $case.wire } catch { $blocked=$true }
    if (-not $blocked) { throw "Invalid frozen data accepted: $($case.name)" }
}
$blocked=$false
try { $null=ConvertFrom-SkyviewProfileInput ('x'*262145) } catch { $blocked=$true }
if (-not $blocked) { throw 'Oversized frozen data accepted.' }
$badBranch='{"schema":1,"projects":[{"projectId":"Course","url":"https://example.test","branch":"unsupported"}]}'
$blocked=$false
try { $null=ConvertFrom-SkyviewProfileInput $badBranch } catch { $blocked=$true }
if (-not $blocked) { throw 'Windows silently ignored a branch field.' }
'FROZEN_PROJECT_INPUT_CONTRACTS_OK'
