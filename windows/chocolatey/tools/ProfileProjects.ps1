# Frozen project data only. Role, source and coordination gates stay in callers.
function ConvertTo-SkyviewProfileString([string]$Value) { return '"'+$Value.Replace('\','\\').Replace('"','\"')+'"' }
function ConvertTo-SkyviewProfileRows([object[]]$Items) {
    if ($null -eq $Items -or $Items.Count -gt 256) { throw 'Invalid reviewed project data.' }
    $seen=New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::Ordinal)
    foreach ($row in $Items) {
        if (($row.PSObject.Properties.Name -join ',') -cne 'projectId,url,branch' -or
            $row.projectId -isnot [string] -or $row.projectId -cnotmatch '\A[A-Za-z0-9_-][A-Za-z0-9._-]{0,127}\z' -or
            -not $seen.Add($row.projectId) -or $row.url -isnot [string] -or
            $row.url -notmatch '^(https://|git@)' -or $row.url -match '\p{Cc}' -or $null -ne $row.branch) {
            throw 'Invalid reviewed project data.'
        }
        # Rebuild plain note-property rows; no command, root or source field.
        [pscustomobject][ordered]@{projectId=$row.projectId;url=$row.url;branch=$null}
    }
}
function ConvertFrom-SkyviewProfileInput([string]$Text) {
    try {
        $utf8=New-Object Text.UTF8Encoding($false,$true)
        if (-not $Text -or $utf8.GetByteCount($Text) -gt 262144) { throw 'size' }
        $value=$Text | ConvertFrom-Json -ErrorAction Stop
        if (($value.PSObject.Properties.Name -join ',') -cne 'schema,projects' -or
            ($value.schema -isnot [int] -and $value.schema -isnot [long]) -or $value.schema -ne 1 -or
            $value.projects -isnot [Array]) { throw 'schema' }
        $rows=@(ConvertTo-SkyviewProfileRows -Items $value.projects)
        $encoded=@(foreach ($row in $rows) {
            '{"projectId":'+(ConvertTo-SkyviewProfileString $row.projectId)+',"url":'+(ConvertTo-SkyviewProfileString $row.url)+',"branch":null}'
        })
        $canonical='{"schema":1,"projects":['+($encoded -join ',')+']}'
        if (-not [string]::Equals($canonical,$Text,[StringComparison]::Ordinal)) { throw 'canonical' }
        return $rows
    } catch { throw 'SDE could not read the reviewed project list. Return to SDE and review setup again.' }
}
function Read-SkyviewProfileInput {
    try {
        $stream=[Console]::OpenStandardInput()
        $buffer=New-Object byte[] 262145
        $total=0
        while ($total -lt $buffer.Length) {
            $count=$stream.Read($buffer,$total,$buffer.Length-$total)
            if ($count -eq 0) { break };$total+=$count
        }
        if ($total -gt 262144) { throw 'size' }
        $utf8=New-Object Text.UTF8Encoding($false,$true)
        ConvertFrom-SkyviewProfileInput ($utf8.GetString($buffer,0,$total))
    } catch { throw 'SDE could not read the reviewed project list. Return to SDE and review setup again.' }
}
