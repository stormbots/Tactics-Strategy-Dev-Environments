$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot '../windows/chocolatey/tools/ProjectReferences.ps1')
function Assert-Reference($condition,$message) { if (-not $condition) { throw $message } }
$vectors=Get-Content -LiteralPath (Join-Path $PSScriptRoot 'fixtures/project-reference-protocol.json') -Raw -Encoding UTF8 | ConvertFrom-Json
foreach ($vector in $vectors) {
    if ($vector.platform -cne 'windows') { continue }
    $text=if ($vector.repeat) { $vector.text * $vector.repeat } else { $vector.text }
    $value=ConvertFrom-SkyviewProjectReferenceProbe @{Code=$vector.code;Text=$text}
    Assert-Reference ($value.status -ceq $vector.expected) "Native wire rejected/accepted incorrectly: $($vector.name)"
    if ($vector.expected -ceq 'unavailable') {
        Assert-Reference ($null -eq $value.workspace -and $value.projects.Count -eq 0) 'Unavailable evidence selected a folder.'
    }
}
$savedVector=$vectors | Where-Object { $_.platform -ceq 'windows' -and $_.name -ceq 'saved' }
$reference=ConvertFrom-SkyviewProjectReferenceProbe @{Code=0;Text=$savedVector.text}
Assert-Reference ((Get-SkyviewReferencedProjectPath $reference 'Course') -ceq 'D:\Course clone') 'Explicit binding ignored.'
Assert-Reference ((Get-SkyviewReferencedProjectPath $reference 'course') -ceq $reference.workspace) 'Case-sensitive binding ignored.'
Assert-Reference ((Get-SkyviewReferencedProjectPath $reference 'Other') -ceq ($reference.workspace+'\Other')) 'Workspace join incorrect.'
Assert-Reference ($null -eq (Get-SkyviewReferencedProjectPath $reference '..\Course')) 'Traversal accepted.'
function Test-SkyviewEditorOrdinaryUser { return $false }
Assert-Reference ((Get-SkyviewProjectReferences).reason -ceq 'normalUserRequired') 'Elevated preference inspection allowed.'
function Test-SkyviewEditorOrdinaryUser { return $true }
$script:referenceQueryCalls=0
function Invoke-SkyviewEditorQuery([string]$Executable,[string[]]$Arguments,[int]$TimeoutMs) {
    $script:referenceQueryCalls++
    Assert-Reference ($Executable -ceq 'C:\Program Files\Skyview Dev Setup\skyview-dev-setup.exe') 'Executable override allowed.'
    Assert-Reference ($Arguments.Count -eq 1 -and $Arguments[0] -ceq '--project-preferences-json' -and $TimeoutMs -eq 6000) 'Native diagnostic contract changed.'
    return @{Code=-1;Text=''}
}
Assert-Reference ((Get-SkyviewProjectReferences).status -ceq 'unavailable' -and $script:referenceQueryCalls -eq 1) 'Failed native query became a default.'
# Restore the real fixed diagnostic runner for the Git integration below.
. (Join-Path $PSScriptRoot '../windows/chocolatey/tools/EditorLocation.ps1')
function Test-SkyviewEditorOrdinaryUser { return $true }
$fixture=Join-Path ([IO.Path]::GetTempPath()) ('sde references '+[guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory $fixture | Out-Null
try {
    $workspace=Join-Path $fixture 'selected workspace';New-Item -ItemType Directory $workspace | Out-Null
    $repo=Join-Path $fixture 'external course clone'
    & git.exe init -q $repo
    if ($LASTEXITCODE -ne 0) { throw 'Could not initialize test repository.' }
    $config=Join-Path $fixture 'repositories.csv'
    "Name,Url,Folder`nCourse,https://example.invalid/course,Course" | Set-Content -LiteralPath $config -Encoding UTF8
    $script:selectedReference=[pscustomobject][ordered]@{schema=1;status='saved';source='savedReference';reason='saved';revision=1;fingerprint=('a'*64);workspace=$workspace;projects=@([pscustomobject]@{projectId='Course';path=$repo})}
    function Get-SkyviewProjectReferences { return $script:selectedReference }
    $results=@(Get-SkyviewProjectReferenceChecks $config)
    Assert-Reference ($results.Count -eq 2 -and @($results | Where-Object Status -cne 'PASS').Count -eq 0) 'Saved external repository did not verify.'
    Assert-Reference (-not (Test-Path -LiteralPath (Join-Path $workspace 'Course'))) 'Validation created a default clone.'
    $script:selectedReference.projects[0].path=Join-Path $fixture 'disconnected'
    $results=@(Get-SkyviewProjectReferenceChecks $config)
    Assert-Reference ($results[0].Status -ceq 'PASS' -and $results[1].Status -ceq 'FAIL') 'Disconnected binding fell back.'
    $script:selectedReference=New-SkyviewUnavailableProjectReferences
    $results=@(Get-SkyviewProjectReferenceChecks $config)
    Assert-Reference ($results.Count -eq 2 -and @($results | Where-Object Status -cne 'FAIL').Count -eq 0) 'Unavailable preferences produced passes.'
    $script:referenceReads=0
    function Get-SkyviewProjectReferences {
        $script:referenceReads++
        return [pscustomobject][ordered]@{schema=1;status='saved';source='savedReference';reason='saved';revision=$script:referenceReads;fingerprint=('a'*64);workspace=$workspace;projects=@([pscustomobject]@{projectId='Course';path=$repo})}
    }
    $results=@(Get-SkyviewProjectReferenceChecks $config)
    Assert-Reference (@($results | Where-Object Status -cne 'FAIL').Count -eq 0 -and $results[0].Message -like '*changed during*') 'Changed generation retained stale passes.'
    function Get-SkyviewProjectReferences { return New-SkyviewUnavailableProjectReferences }
    'wrong,header' | Set-Content -LiteralPath $config -Encoding UTF8
    $results=@(Get-SkyviewProjectReferenceChecks $config)
    Assert-Reference (@($results | Where-Object Message -like '*project list*').Count -eq 1) 'Unknown configuration was accepted.'
} finally { Remove-Item -LiteralPath $fixture -Recurse -Force }
Write-Output 'Saved project reference protocol and validator contracts passed.'
