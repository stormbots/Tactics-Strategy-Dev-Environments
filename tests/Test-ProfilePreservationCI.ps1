# Disposable native CI only; real profile script, real non-admin account/files.
# Controlled empty extension/repository inputs avoid external downloads. This is
# the shared Install/Repair PROFILE phase, not another full package installation.
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'Disposable GitHub runner required.' }
$coordination = 'C:\ProgramData\SkyviewRoboticsCoordination'
if (Test-Path (Join-Path $coordination 'transaction.json')) { throw 'Unexpected retained transaction; do not clear it.' }
if (@(Import-Csv 'C:\ProgramData\SkyviewRobotics\repositories.csv').Count -ne 0) { throw 'Expected empty disposable repository policy.' }
$backend = Join-Path $PSScriptRoot '../windows/chocolatey/tools'
$fixture = Join-Path 'C:\Users\Public' ('SdeProfileProbe-' + [guid]::NewGuid().ToString('N'))
$user = 'SdeProfile' + [guid]::NewGuid().ToString('N').Substring(0,6)
$created = $false
New-Item -ItemType Directory $fixture | Out-Null
try {
    foreach ($name in @('Configure-SkyviewUser.ps1','EditorExtensions.ps1','EditorLocation.ps1','ProjectLocation.ps1','Inspect-SkyviewProjectLocation.ps1','ProjectReferences.ps1','ProfileProjects.ps1','Coordination.ps1','Setup-SkyviewRepositories.ps1','settings.json')) {
        Copy-Item (Join-Path $backend $name) $fixture
        if ((Get-FileHash (Join-Path $fixture $name)).Hash -cne (Get-FileHash (Join-Path $backend $name)).Hash) { throw 'Profile code copy changed.' }
    }
    & git.exe init -q (Join-Path $fixture 'foreign repository')
    if ($LASTEXITCODE -ne 0) { throw 'Could not prepare foreign-owned Git fixture.' }
    '# Controlled empty extension fixture' | Set-Content (Join-Path $fixture 'extensions.txt') -Encoding UTF8
    $probe = Join-Path $fixture 'student.ps1'
    @'
$ErrorActionPreference = 'Stop'
$principal = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Expected actual standard user.' }
$env:HOME = $env:USERPROFILE
Remove-Item Env:GIT_CONFIG_GLOBAL -ErrorAction SilentlyContinue
Remove-Item Env:GIT_CONFIG_SYSTEM -ErrorAction SilentlyContinue
$env:GIT_CONFIG_NOSYSTEM = '1'
$env:Path = [Environment]::GetEnvironmentVariable('Path','Machine') + ';' + [Environment]::GetEnvironmentVariable('Path','User')
& git config --global user.name 'Synthetic Student'
if ($LASTEXITCODE -ne 0) { throw 'Could not prepare fixture Git identity.' }
& git config --global user.email 'student@example.invalid'
if ($LASTEXITCODE -ne 0) { throw 'Could not prepare fixture Git identity.' }
& git config --global init.defaultBranch student-choice
if ($LASTEXITCODE -ne 0) { throw 'Could not prepare fixture Git preference.' }
& git config --global fetch.prune no
if ($LASTEXITCODE -ne 0) { throw 'Could not prepare fixture Git Boolean.' }
# Leave pull.ff unset and require it to remain unset through both profile runs.
$gitConfig = Join-Path $env:USERPROFILE '.gitconfig'
$beforeGit = (Get-FileHash $gitConfig).Hash
$project = Join-Path 'C:\Development' ('SdeProfile-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory $project | Out-Null
$sentinel = Join-Path $project 'student-project.txt'
$utf8 = New-Object Text.UTF8Encoding($false)
[IO.File]::WriteAllText($sentinel,'synthetic student project bytes',$utf8)
$beforeProject = (Get-FileHash $sentinel).Hash
$settings = Join-Path $env:APPDATA 'VSCodium\User\settings.json'
New-Item -ItemType Directory (Split-Path $settings) -Force | Out-Null
[IO.File]::WriteAllText($settings,"// student JSONC`n{`"editor.fontSize`":19,`"sde.fixture`":`"keep`"}`n",$utf8)
$beforeSettings = (Get-FileHash $settings).Hash
for ($attempt = 0; $attempt -lt 2; $attempt++) {
    & 'C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe' -NoProfile -NonInteractive -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'Configure-SkyviewUser.ps1')
    if ($LASTEXITCODE -ne 0) { throw 'Real standard-user profile phase failed.' }
    if ((Get-FileHash $sentinel).Hash -cne $beforeProject) { throw 'Existing student project changed.' }
    if ((Get-FileHash $settings).Hash -cne $beforeSettings) { throw 'Existing editor settings changed.' }
    if ((Get-FileHash $gitConfig).Hash -cne $beforeGit) { throw 'Existing Git configuration bytes changed.' }
    if (Test-Path 'C:\ProgramData\SkyviewRoboticsCoordination\transaction.json') { throw 'Unexpected system transaction after profile setup.' }
}
foreach ($missing in @($false,$true)) {
    if ($missing) { Remove-Item -LiteralPath $settings }
    else { [IO.File]::WriteAllText($settings,'',$utf8) }
    & 'C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe' -NoProfile -NonInteractive -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'Configure-SkyviewUser.ps1')
    if ($LASTEXITCODE -ne 0) { throw 'Profile phase failed for default preferences.' }
    if ($missing) { if (Test-Path -LiteralPath $settings) { throw 'Missing preferences were silently created.' } }
    elseif ((Get-Item -LiteralPath $settings).Length -ne 0) { throw 'Empty preferences were replaced.' }
    if ((Get-FileHash $gitConfig).Hash -cne $beforeGit -or (Get-FileHash $sentinel).Hash -cne $beforeProject) { throw 'Project/Git changed while preserving default preferences.' }
    if (Test-Path 'C:\ProgramData\SkyviewRoboticsCoordination\transaction.json') { throw 'Unexpected system transaction after profile setup.' }
}
foreach ($check in @(@('user.name','Synthetic Student'),@('user.email','student@example.invalid'),@('init.defaultBranch','student-choice'),@('fetch.prune','no'))) {
    $actual = & git config --global $check[0]
    if ($LASTEXITCODE -ne 0 -or $actual -cne $check[1]) { throw 'Identity or Git preference preservation failed.' }
}
& git config --global --get pull.ff
if ($LASTEXITCODE -ne 1) { throw 'An unset Git preference was changed.' }
if ((Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced').HideFileExt -ne 0) { throw 'Disclosed Explorer configuration not applied.' }
# Real worker stdin after normal source/coordination admission; no kill deadline.
function Invoke-FrozenProfile([string]$Body,[switch]$Reject) {
    $inputFile=Join-Path $env:USERPROFILE ('frozen-'+[guid]::NewGuid().ToString('N')+'.json')
    [IO.File]::WriteAllText($inputFile,$Body,$utf8)
    $out=$inputFile+'.stdout';$err=$inputFile+'.stderr'
    $worker=Join-Path $PSScriptRoot 'Configure-SkyviewUser.ps1'
    $workerArguments='-NoProfile -NonInteractive -ExecutionPolicy Bypass -File "'+$worker+'" -FrozenProjects'
    $child=Start-Process 'C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe' -ArgumentList $workerArguments -PassThru -WindowStyle Hidden -RedirectStandardInput $inputFile -RedirectStandardOutput $out -RedirectStandardError $err
    try {
        [void]$child.Handle
        $child.WaitForExit()
        $text=[IO.File]::ReadAllText($out)+[IO.File]::ReadAllText($err)
        if ($null -eq $child.ExitCode -or ($Reject -and $child.ExitCode -eq 0) -or (-not $Reject -and $child.ExitCode -ne 0)) { throw 'Frozen profile worker outcome was incorrect.' }
        return $text
    } finally { $child.Dispose() }
}
$markerId='frozen-input-'+[guid]::NewGuid().ToString('N').Substring(0,8)
$marker=Join-Path 'C:\Development' $markerId
New-Item -ItemType Directory $marker | Out-Null
$markerFile=Join-Path $marker 'keep.txt';[IO.File]::WriteAllText($markerFile,'keep frozen fixture',$utf8)
$null=Invoke-FrozenProfile '{"schema":1,"projects":[]}'
$body='{"schema":1,"projects":[{"projectId":"'+$markerId+'","url":"https://example.invalid/must-not-clone","branch":null}]}'
$output=Invoke-FrozenProfile $body
if (-not $output.Contains($markerId) -or [IO.File]::ReadAllText($markerFile) -cne 'keep frozen fixture') { throw 'Frozen list was not used or existing files changed.' }
# A malformed data payload cannot become a workspace override or even apply the
# accepted filename change before its input was checked.
$explorer='HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'
Set-ItemProperty $explorer -Name HideFileExt -Type DWord -Value 1
$bad=Invoke-FrozenProfile '{"schema":1,"projects":[],"root":"C:\\unreviewed"}' -Reject
if (-not ([regex]::Replace($bad,'\s+',' ')).Contains('reviewed project list') -or (Get-ItemProperty $explorer).HideFileExt -ne 1) { throw 'Malformed frozen input changed profile settings.' }
# Fixture restoration only; filename visibility remains a required acceptance gate.
Set-ItemProperty $explorer -Name HideFileExt -Type DWord -Value 0
if ((Get-FileHash $gitConfig).Hash -cne $beforeGit -or (Get-FileHash $sentinel).Hash -cne $beforeProject) { throw 'Frozen profile changed preserved data.' }
Write-Output 'SDE_FROZEN_PROFILE_PROJECTS_WINDOWS_OK'
. (Join-Path $PSScriptRoot 'ProjectLocation.ps1')
$source=Join-Path $env:USERPROFILE 'worktree source'
$linked=Join-Path $env:USERPROFILE 'linked worktree'
& git.exe init -q $source
if ($LASTEXITCODE -ne 0) { throw 'Could not initialize student repository.' }
& git.exe -C $source -c commit.gpgsign=false commit -qm fixture --allow-empty
if ($LASTEXITCODE -ne 0) { throw 'Could not prepare student repository commit.' }
& git.exe -C $source worktree add -qb student-worktree $linked
if ($LASTEXITCODE -ne 0) { throw 'Could not prepare student worktree.' }
$dirty=Join-Path $linked 'uncommitted.txt'
[IO.File]::WriteAllText($dirty,'keep student work',$utf8)
$dirtyHash=(Get-FileHash $dirty).Hash
$localConfig=(Get-FileHash (Join-Path $source '.git/config')).Hash
if ((Get-SkyviewProjectLocation $source).status -cne 'verified') { throw 'Real standard-user repository did not verify.' }
if ((Get-SkyviewProjectLocation $linked).status -cne 'verified') { throw 'Real standard-user worktree did not verify.' }
if ((Get-SkyviewProjectLocation (Join-Path $PSScriptRoot 'foreign repository')).status -cne 'incomplete') { throw 'Git ownership trust refusal was bypassed.' }
. (Join-Path $PSScriptRoot 'ProjectReferences.ps1')
# Observe the original production query once; do not replace or retry its result.
$script:referenceOriginalQuery=(Get-Command Invoke-SkyviewEditorQuery -CommandType Function).ScriptBlock
$script:referenceFirstQuery=$null
$script:referenceQueryCount=0
function Invoke-SkyviewEditorQuery([string]$Executable,[string[]]$Arguments,[int]$TimeoutMs,[string[]]$RemoveEnvironment=@()) {
    $script:referenceQueryCount++
    $result=& $script:referenceOriginalQuery $Executable $Arguments $TimeoutMs $RemoveEnvironment
    $script:referenceFirstQuery=$result
    return $result
}
try { $first=Get-SkyviewProjectReferences }
finally { Set-Item -Path Function:Invoke-SkyviewEditorQuery -Value $script:referenceOriginalQuery }
if ($script:referenceQueryCount -ne 1) { throw 'Expected exactly one real native preference query.' }
if ($first.status -cne 'notSaved' -or $first.workspace -cne 'C:\Development') {
    # Only bounded synthetic-account metadata, never raw command output, paths,
    # ACL/SID dumps, environment contents or retained owner evidence.
    $native=$script:referenceFirstQuery
    $wireStatus='unreadable';$wireReason='unreadable';$wireFields=0;$wireDefault=$false
    try {
        $wire=$native.Text | ConvertFrom-Json -ErrorAction Stop
        $wireFields=@($wire.PSObject.Properties).Count
        if ($wire.status -cin @('notSaved','saved','unavailable')) { $wireStatus=$wire.status }
        if ($wire.reason -cin @('notSaved','saved','normalUserRequired','unsupportedPath','storageUnavailable','invalidRecord','changed')) { $wireReason=$wire.reason }
        $wireDefault=$wire.workspace -ceq 'C:\Development'
    } catch { }
    $self=[Security.Principal.WindowsIdentity]::GetCurrent().User.Value
    function Get-ReferenceOwnerClass([string]$Sid) {
        if ($Sid -ceq $self) { return 'self' }
        if ($Sid -ceq 'S-1-5-18') { return 'system' }
        if ($Sid -ceq 'S-1-5-32-544') { return 'administrators' }
        if ($Sid -ceq 'S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464') { return 'servicing' }
        return 'other'
    }
    $roots=@()
    foreach ($kind in @('UserProfile','LocalApplicationData')) {
        $path=[Environment]::GetFolderPath($kind)
        for ($depth=0; $depth -lt 16 -and $path; $depth++) {
            $ownerClass='unavailable';$present=$false;$foreignModify=0;$reparse=$false
            try {
                $item=Get-Item -LiteralPath $path -Force -ErrorAction Stop
                $present=$item.PSIsContainer
                $reparse=[bool]($item.Attributes -band [IO.FileAttributes]::ReparsePoint)
                $acl=Get-Acl -LiteralPath $path -ErrorAction Stop
                $ownerClass=Get-ReferenceOwnerClass ($acl.GetOwner([Security.Principal.SecurityIdentifier]).Value)
                $mask=if ($depth -eq 0) { 0x500d0156 } else { 0x500d0040 }
                foreach ($rule in $acl.GetAccessRules($true,$true,[Security.Principal.SecurityIdentifier])) {
                    if ($rule.AccessControlType -ne 'Allow' -or ($rule.PropagationFlags -band [Security.AccessControl.PropagationFlags]::InheritOnly)) { continue }
                    $class=Get-ReferenceOwnerClass $rule.IdentityReference.Value
                    $trusted=$class -in @('self','system','administrators') -or ($depth -gt 0 -and $class -eq 'servicing')
                    if (-not $trusted -and ([long]$rule.FileSystemRights -band $mask)) { $foreignModify++ }
                }
            } catch { }
            $roots+=@{kind=$kind;depth=$depth;present=$present;ownerClass=$ownerClass;foreignModify=$foreignModify;reparse=$reparse}
            $parent=[IO.Directory]::GetParent($path)
            if ($null -eq $parent) { break };$path=$parent.FullName
        }
    }
    $diagnostic=[ordered]@{schema=1;adapterStatus=$first.status;adapterReason=$first.reason;nativeExit=$native.Code;nativeBytes=[Text.Encoding]::UTF8.GetByteCount($native.Text);wireStatus=$wireStatus;wireReason=$wireReason;wireFields=$wireFields;wireDefaultMatches=$wireDefault;executablePresent=(Test-Path -LiteralPath 'C:\Program Files\Skyview Dev Setup\skyview-dev-setup.exe' -PathType Leaf);roots=$roots}
    Write-Output ('SDE_REFERENCE_FIRST_USE_DIAGNOSTIC|'+($diagnostic | ConvertTo-Json -Depth 4 -Compress))
    throw 'Real native first-use source did not verify.'
}
# Synthetic standard-user account only; no owner-machine preference is touched.
$workspace=Join-Path $env:USERPROFILE 'chosen workspace'
New-Item -ItemType Directory $workspace | Out-Null
$projectId='Selected-'+[guid]::NewGuid().ToString('N')
$list=Join-Path $env:USERPROFILE 'validation-repositories.csv'
[IO.File]::WriteAllText($list,"Name,Url,Folder`nCourse,https://example.invalid/course,$projectId`n",$utf8)
$base=Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'org.skyviewrobotics.devsetup'
$store=Join-Path $base 'project-locations'
New-Item -ItemType Directory $store -Force | Out-Null
$sid=[Security.Principal.WindowsIdentity]::GetCurrent().User.Value
$sddl="O:${sid}D:P(A;;FA;;;${sid})(A;;FA;;;SY)(A;;FA;;;BA)"
foreach ($directory in @($base,$store)) {
    $acl=New-Object Security.AccessControl.DirectorySecurity
    $acl.SetSecurityDescriptorSddlForm($sddl)
    Set-Acl -LiteralPath $directory -AclObject $acl
}
$record=Join-Path $store 'references.json'
$reference=[ordered]@{schema=1;platform='windows';revision=1;workspace=$workspace;projects=@([ordered]@{projectId=$projectId;path=$linked})}
[IO.File]::WriteAllText($record,($reference | ConvertTo-Json -Depth 5 -Compress),$utf8)
$acl=New-Object Security.AccessControl.FileSecurity
$acl.SetSecurityDescriptorSddlForm($sddl)
Set-Acl -LiteralPath $record -AclObject $acl
if ((Get-SkyviewProjectReferences).status -cne 'saved') { throw 'Real native saved reference was unavailable.' }
$unicodeProbe=Join-Path $env:USERPROFILE ('inspection '+[char]0x5b66+[char]0x751f)
& git.exe -C $source worktree add -qb inspector-unicode $unicodeProbe
if ($LASTEXITCODE -ne 0) { throw 'Could not prepare the owned Unicode inspector worktree.' }
$probe=& 'C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe' -NoProfile -NonInteractive -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'Inspect-SkyviewProjectLocation.ps1') -Path $unicodeProbe
if ($LASTEXITCODE -ne 0) { throw 'Fixed normal-user project inspector failed.' }
$working=$probe | ConvertFrom-Json
if ($working.schema -ne 1 -or $working.status -cne 'verified' -or -not [string]::Equals($working.root,$unicodeProbe,[StringComparison]::OrdinalIgnoreCase)) { throw 'Project inspector lost the selected working-folder identity or Unicode path.' }
$checks=@(Get-SkyviewProjectReferenceChecks $list)
if ($checks.Count -ne 2 -or @($checks | Where-Object Status -cne 'PASS').Count) { throw 'Saved standard-user worktree did not validate.' }
function Invoke-RejectedWorkspaceStep([string]$Script,[string[]]$Options=@(),[string]$Message) {
    $out=Join-Path $env:USERPROFILE ('rejected-'+[guid]::NewGuid().ToString('N')+'.stdout')
    $err=$out+'.stderr'
    $arguments=@('-NoProfile','-NonInteractive','-ExecutionPolicy','Bypass','-File',$Script)+$Options
    $quoted=@($arguments | ForEach-Object { '"'+(($_ -replace '(\\*)"','$1$1\"') -replace '(\\+)$','$1$1')+'"' }) -join ' '
    # Do not impose a kill deadline on profile/installer workers. The intended
    # rejection happens before any such work; even its negative control is kept.
    $child=Start-Process 'C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe' -ArgumentList $quoted -PassThru -WindowStyle Hidden -RedirectStandardOutput $out -RedirectStandardError $err
    try {
        [void]$child.Handle
        $child.WaitForExit()
        $errorText=[regex]::Replace([IO.File]::ReadAllText($err),'\s+',' ')
        if ($child.ExitCode -eq 0 -or $null -eq $child.ExitCode -or -not $errorText.Contains($Message)) { throw 'Workspace step did not reject the unsupported reference as expected.' }
    } finally { $child.Dispose() }
}
$explorer='HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'
Set-ItemProperty $explorer -Name HideFileExt -Type DWord -Value 1
Invoke-RejectedWorkspaceStep -Script (Join-Path $PSScriptRoot 'Configure-SkyviewUser.ps1') -Message 'cannot use your saved workspace'
if ((Get-ItemProperty $explorer).HideFileExt -ne 1) { throw 'Rejected profile step changed filename visibility.' }
Set-ItemProperty $explorer -Name HideFileExt -Type DWord -Value 0
$override=Join-Path $env:USERPROFILE 'unreviewed workspace'
Invoke-RejectedWorkspaceStep -Script (Join-Path $PSScriptRoot 'Setup-SkyviewRepositories.ps1') -Options @('-Config',$list,'-Root',$override) -Message 'cannot use your saved workspace'
if (Test-Path -LiteralPath $override) { throw 'Saved reference created an unreviewed root.' }
$beforeReference=(Get-FileHash -LiteralPath $record).Hash
& 'C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe' -NoProfile -NonInteractive -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'Configure-SkyviewUser.ps1') -ProfileOnly
if ($LASTEXITCODE -ne 0) { throw 'Saved-location settings-only profile failed.' }
if ((Get-FileHash -LiteralPath $record).Hash -cne $beforeReference -or (Get-FileHash -LiteralPath $sentinel).Hash -cne $beforeProject) { throw 'Settings-only profile changed saved reference or project bytes.' }
if (Test-Path -LiteralPath (Join-Path $workspace $projectId)) { throw 'Settings-only profile cloned into the selected workspace.' }
if ((Get-ItemProperty $explorer).HideFileExt -ne 0) { throw 'Required filename visibility was lost.' }
Write-Host 'SDE_SAVED_LOCATION_PROFILE_ONLY_WINDOWS_OK'
$reference.revision=2
$reference.projects[0].path=Join-Path $env:USERPROFILE 'disconnected course'
[IO.File]::WriteAllText($record,($reference | ConvertTo-Json -Depth 5 -Compress),$utf8)
$checks=@(Get-SkyviewProjectReferenceChecks $list)
if ($checks.Count -ne 2 -or $checks[0].Status -cne 'PASS' -or $checks[1].Status -cne 'FAIL') { throw 'Disconnected reference fell back or falsely passed.' }
if ((Test-Path -LiteralPath (Join-Path $workspace $projectId)) -or (Test-Path -LiteralPath (Join-Path 'C:\Development' $projectId))) { throw 'Validation created a default project clone.' }
# This record belongs only to the newly created disposable account. Remove the
# synthetic reference to exercise the remaining default-only root-override gate.
Remove-Item -LiteralPath $record
if ((Get-SkyviewProjectReferences).status -cne 'notSaved') { throw 'Synthetic first-use restoration failed.' }
Invoke-RejectedWorkspaceStep -Script (Join-Path $PSScriptRoot 'Setup-SkyviewRepositories.ps1') -Options @('-Config',$list,'-Root',$override) -Message 'different folder'
if (Test-Path -LiteralPath $override) { throw 'Default-only setup accepted a root override.' }
Write-Output 'SDE_LEGACY_SETUP_REFERENCE_GUARD_WINDOWS_OK'
Write-Output 'SDE_SAVED_PROJECT_VALIDATION_STANDARD_USER_WINDOWS_OK'
if ((Get-FileHash $dirty).Hash -cne $dirtyHash -or (Get-FileHash (Join-Path $source '.git/config')).Hash -cne $localConfig -or (Get-FileHash $gitConfig).Hash -cne $beforeGit) { throw 'Read-only project inspection changed student files/configuration.' }
Write-Output 'SDE_PROJECT_WORKTREE_STANDARD_USER_WINDOWS_OK'
Write-Output 'SDE_PROFILE_PRESERVATION_WINDOWS_OK'
exit 0
'@ | Set-Content $probe -Encoding UTF8
    $password = ConvertTo-SecureString ('Ci!' + [guid]::NewGuid().ToString('N') + 'aA7') -AsPlainText -Force
    $credential = New-Object Management.Automation.PSCredential("$env:COMPUTERNAME\$user",$password)
    New-LocalUser -Name $user -Password $password -AccountNeverExpires -PasswordNeverExpires | Out-Null
    $created = $true
    Add-LocalGroupMember -SID 'S-1-5-32-545' -Member $user
    Start-Service seclogon
    $stdout = Join-Path $fixture 'stdout.txt'; $stderr = Join-Path $fixture 'stderr.txt'
    $process = Start-Process 'C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe' -ArgumentList "-NoProfile -NonInteractive -ExecutionPolicy Bypass -File `"$probe`"" -Credential $credential -LoadUserProfile -WindowStyle Hidden -PassThru -RedirectStandardOutput $stdout -RedirectStandardError $stderr
    [void]$process.Handle
    $process.WaitForExit()
    if ($process.ExitCode -ne 0 -or -not (Select-String $stdout -Pattern '^SDE_PROFILE_PRESERVATION_WINDOWS_OK\s*$')) {
        # Synthetic output only; never credential/environment/profile dumps.
        Get-Content $stdout,$stderr | Write-Output
        throw 'Profile preservation fixture failed.'
    }
    $process.Dispose()
    if (-not (Select-String $stdout -Pattern '^SDE_FROZEN_PROFILE_PROJECTS_WINDOWS_OK\s*$')) { throw 'Required frozen profile proof was not emitted.' }
    Write-Output 'SDE_FROZEN_PROFILE_PROJECTS_WINDOWS_OK'
    Write-Output 'SDE_PROFILE_PRESERVATION_WINDOWS_OK'
} finally {
    if ($created) { Remove-LocalUser $user }
    # Keep synthetic files on failure for diagnosis; never delete journals/locks.
}
$global:LASTEXITCODE = 0
