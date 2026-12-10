# Read-only native protocol consumer. No saved-file/storage-root reconstruction.
. (Join-Path $PSScriptRoot 'EditorLocation.ps1')
. (Join-Path $PSScriptRoot 'ProjectLocation.ps1')
function New-SkyviewUnavailableProjectReferences([string]$Reason='storageUnavailable') {
    [pscustomobject][ordered]@{schema=1;status='unavailable';source='unavailable';reason=$Reason;revision=$null;fingerprint=$null;workspace=$null;projects=@()}
}
function Test-SkyviewProjectId($Value) {
    return $Value -is [string] -and $Value -cmatch '\A[A-Za-z0-9_-][A-Za-z0-9._-]{0,127}\z'
}
function Test-SkyviewReferencePath($Value) {
    if ($Value -isnot [string] -or $Value -cnotmatch '\A[A-Za-z]:\\' -or $Value.Contains('/') -or
        $Value -match '[\p{Cc}|\u202a-\u202e\u2066-\u2069]' -or [Text.Encoding]::UTF8.GetByteCount($Value) -gt 4096) { return $false }
    if ($Value.Length -eq 3) { return $true }
    foreach ($part in $Value.Substring(3).Split('\')) {
        if (-not $part -or $part -in @('.','..') -or $part -match '[. ]$|[:*?<>"]' -or
            $part.Split('.')[0].ToUpperInvariant() -in @('CON','PRN','AUX','NUL','COM1','COM2','COM3','COM4','COM5','COM6','COM7','COM8','COM9','LPT1','LPT2','LPT3','LPT4','LPT5','LPT6','LPT7','LPT8','LPT9')) { return $false }
    }
    return $true
}
function ConvertTo-SkyviewReferenceString([string]$Value) { return '"'+$Value.Replace('\','\\').Replace('"','\"')+'"' }
function ConvertFrom-SkyviewProjectReferenceProbe($Probe) {
    try {
        if ($Probe.Text -isnot [string] -or [Text.Encoding]::UTF8.GetByteCount($Probe.Text) -gt 32768) { throw 'size' }
        $value=$Probe.Text | ConvertFrom-Json -ErrorAction Stop
        if (($value.PSObject.Properties.Name -join ',') -cne 'schema,status,source,reason,revision,fingerprint,workspace,projects' -or
            ($value.schema -isnot [int] -and $value.schema -isnot [long]) -or $value.schema -ne 1 -or $value.projects -isnot [Array]) { throw 'schema' }
        $bindings=New-Object 'System.Collections.Generic.List[string]'
        $revision='null';$fingerprint='null';$workspace='null'
        switch -CaseSensitive ($value.status) {
            'unavailable' {
                if ($Probe.Code -ne 75 -or $value.source -cne 'unavailable' -or
                    $value.reason -cnotin @('normalUserRequired','unsupportedPath','storageUnavailable','invalidRecord','changed') -or
                    $null -ne $value.revision -or $null -ne $value.fingerprint -or $null -ne $value.workspace -or $value.projects.Count) { throw 'unavailable' }
            }
            'notSaved' {
                if ($Probe.Code -ne 0 -or $value.source -cne 'defaultProposal' -or $value.reason -cne 'notSaved' -or
                    $null -ne $value.revision -or $null -ne $value.fingerprint -or $value.projects.Count -or -not (Test-SkyviewReferencePath $value.workspace)) { throw 'default' }
                $workspace=ConvertTo-SkyviewReferenceString $value.workspace
            }
            'saved' {
                if ($Probe.Code -ne 0 -or $value.source -cne 'savedReference' -or $value.reason -cne 'saved' -or
                    ($value.revision -isnot [int] -and $value.revision -isnot [long]) -or $value.revision -lt 1 -or $value.revision -gt 9007199254740991 -or
                    $value.fingerprint -isnot [string] -or $value.fingerprint -cnotmatch '\A[0-9a-f]{64}\z' -or
                    -not (Test-SkyviewReferencePath $value.workspace) -or $value.projects.Count -gt 64) { throw 'saved' }
                $revision=$value.revision.ToString([Globalization.CultureInfo]::InvariantCulture)
                $fingerprint=ConvertTo-SkyviewReferenceString $value.fingerprint
                $workspace=ConvertTo-SkyviewReferenceString $value.workspace
                $seen=New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::Ordinal)
                foreach ($binding in $value.projects) {
                    if (($binding.PSObject.Properties.Name -join ',') -cne 'projectId,path' -or -not (Test-SkyviewProjectId $binding.projectId) -or
                        -not $seen.Add($binding.projectId) -or -not (Test-SkyviewReferencePath $binding.path)) { throw 'binding' }
                    $bindings.Add('{"projectId":'+(ConvertTo-SkyviewReferenceString $binding.projectId)+',"path":'+(ConvertTo-SkyviewReferenceString $binding.path)+'}')
                }
            }
            default { throw 'status' }
        }
        # Require the fixed native producer's canonical wire representation.
        # ConvertFrom-Json alone can lose duplicate keys on Windows PowerShell.
        $wire='{"schema":1,"status":'+(ConvertTo-SkyviewReferenceString $value.status)+',"source":'+(ConvertTo-SkyviewReferenceString $value.source)+',"reason":'+(ConvertTo-SkyviewReferenceString $value.reason)+',"revision":'+$revision+',"fingerprint":'+$fingerprint+',"workspace":'+$workspace+',"projects":['+($bindings -join ',')+']}'
        if ($wire -cne $Probe.Text) { throw 'wire' }
        return $value
    } catch { return New-SkyviewUnavailableProjectReferences }
}
function Get-SkyviewProjectReferences {
    if (-not (Test-SkyviewEditorOrdinaryUser)) { return New-SkyviewUnavailableProjectReferences 'normalUserRequired' }
    $probe=Invoke-SkyviewEditorQuery 'C:\Program Files\Skyview Dev Setup\skyview-dev-setup.exe' @('--project-preferences-json') 6000
    return ConvertFrom-SkyviewProjectReferenceProbe $probe
}
function Get-SkyviewReferencedProjectPath($Reference,[string]$Name) {
    if (-not (Test-SkyviewProjectId $Name) -or $Reference.status -cnotin @('saved','notSaved')) { return $null }
    foreach ($binding in $Reference.projects) { if ($binding.projectId -ceq $Name) { return $binding.path } }
    $path=$Reference.workspace.TrimEnd('\')+'\'+$Name
    if (Test-SkyviewReferencePath $path) { return $path }
    return $null
}
function Test-SkyviewWorkspaceAccess([string]$Path) {
    try {
        if (-not (Test-SkyviewReferencePath $Path)) { return $false }
        $folder=Get-Item -LiteralPath $Path -Force -ErrorAction Stop
        if (-not $folder.PSIsContainer) { return $false }
        $part=$folder
        while ($part) {
            if ($part.Attributes -band [IO.FileAttributes]::ReparsePoint) { return $false }
            $part=$part.Parent
        }
        $enumerator=[IO.Directory]::EnumerateFileSystemEntries($Path).GetEnumerator()
        try { $null=$enumerator.MoveNext() } finally { $enumerator.Dispose() }
        return $true
    } catch { return $false }
}
function Get-SkyviewProjectReferenceChecks([string]$Config) {
    $reference=Get-SkyviewProjectReferences
    $before=$reference | ConvertTo-Json -Compress -Depth 6
    $results=New-Object 'System.Collections.Generic.List[object]'
    $available=$reference.status -cin @('saved','notSaved') -and (Test-SkyviewWorkspaceAccess $reference.workspace)
    $results.Add([pscustomobject]@{Status=$(if ($available) {'PASS'} else {'FAIL'});Message=$(if ($available) {'Development workspace is available.'} else {'SDE could not check your workspace folder. Check the drive and folder access. Your saved choice has not been changed.'})})
    try {
        $repos=@()
        if (Test-Path -LiteralPath $Config -ErrorAction Stop) {
            $stream=[IO.File]::OpenRead($Config)
            try {
                $bytes=New-Object byte[] 65537
                $total=0
                while ($total -lt $bytes.Length) {
                    $count=$stream.Read($bytes,$total,$bytes.Length-$total)
                    if ($count -eq 0) { break };$total+=$count
                }
                if ($total -gt 65536) { throw 'config size' }
                $utf8=New-Object Text.UTF8Encoding($false,$true)
                $text=$utf8.GetString($bytes,0,$total).TrimStart([char]0xfeff)
                if (($text -split '\r?\n',2)[0] -cne 'Name,Url,Folder') { throw 'config header' }
                $repos=@($text | ConvertFrom-Csv -ErrorAction Stop)
            } finally { $stream.Dispose() }
            if ($repos.Count -gt 256) { throw 'config rows' }
        }
        foreach ($repo in $repos) {
            if (-not $repo.Url) { continue }
            $name=if ($repo.Folder) { $repo.Folder } else { $repo.Name }
            $path=Get-SkyviewReferencedProjectPath $reference $name
            $passed=$path -and (Get-SkyviewProjectLocation $path).status -ceq 'verified'
            $results.Add([pscustomobject]@{Status=$(if ($passed) {'PASS'} else {'FAIL'});Message=$(if ($passed) {"Configured repository working folder verified: $name"} elseif (Test-SkyviewProjectId $name) {"SDE could not check the project folder for $name. Review its saved location and Git access. Your files have not been changed."} else {'SDE could not read a configured project name. Create a support report.'})})
        }
    } catch { $results.Add([pscustomobject]@{Status='FAIL';Message='SDE could not read the configured project list. Create a support report.'}) }
    $after=Get-SkyviewProjectReferences | ConvertTo-Json -Compress -Depth 6
    if ($before -cne $after) {
        foreach ($result in $results) { $result.Status='FAIL';$result.Message='Your workspace choice changed during the check. Check again to get current results.' }
    }
    return $results.ToArray()
}

function Get-SkyviewLegacySetupWorkspace([string]$ExpectedRoot) {
    # Eligibility only: neither a saved-location review nor operation authority.
    $reference=Get-SkyviewProjectReferences
    if ($reference.status -ceq 'saved') {
        throw 'This setup path cannot use your saved workspace yet. Your saved choice has been kept. Open SDE and create a support report before trying setup again.'
    }
    if ($reference.status -cne 'notSaved' -and $reference.reason -ceq 'normalUserRequired') {
        throw 'Run workspace setup without administrator privileges. Open SDE from your normal account.'
    }
    if ($reference.status -cne 'notSaved') {
        throw 'SDE could not read your workspace choice. Check access to your account files and create a support report. This profile step has not changed your workspace or editor.'
    }
    if ($ExpectedRoot -and -not [string]::Equals($ExpectedRoot,$reference.workspace,[StringComparison]::OrdinalIgnoreCase)) {
        throw 'Your workspace choice changed or this command selected a different folder. Setup has stopped. Keep your saved choice and create a support report in SDE.'
    }
    return $reference.workspace
}
