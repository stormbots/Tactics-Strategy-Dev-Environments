"""Real Linux profile script on a disposable installed native CI host/Mint.

Controlled empty extension list: no extension/network installation is claimed.
Real coordination, Bash, Git, jq, user identity and filesystem are exercised.
"""
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path('/var/lib/skyview-robotics-coordination')


def main(backend=None):
    if os.environ.get('GITHUB_ACTIONS') != 'true' or os.geteuid() != 0:
        raise RuntimeError('Disposable root GitHub runner required.')
    if backend is None:
        backend = Path('/usr/lib/Skyview Dev Setup/backend/linux')
    # Do not replace a native journal, deployed repository policy or owner data.
    assert not (ROOT / 'transaction.json').exists()
    assert not Path('/etc/skyview-robotics/student-dev/repositories.csv').exists()
    assert shutil.which('git') and shutil.which('jq'), 'Git/jq fixture dependencies required'
    with tempfile.TemporaryDirectory(prefix='sde-profile-ci-', dir='/var/lib') as directory:
        fixture = Path(directory)
        fixture.chmod(0o755)
        (fixture / 'lib').mkdir()
        (fixture / 'config').mkdir()
        for name in ('common.sh', 'coordination.sh', 'coordination.py', 'project_location.py', 'project_references.py', 'editor_location.py', 'profile_projects.py'):
            shutil.copyfile(backend / 'lib' / name, fixture / 'lib' / name)
        script = fixture / 'Configure-SkyviewUser.sh'
        shutil.copyfile(backend / script.name, script)
        shutil.copyfile(backend / 'Install-SkyviewStudentDev.sh', fixture / 'Install-SkyviewStudentDev.sh')
        assert script.read_bytes() == (backend / script.name).read_bytes()
        shutil.copyfile(backend / 'config/codium-settings.json', fixture / 'config/codium-settings.json')
        (fixture / 'extensions.txt').write_text('# Controlled empty extension fixture\n')
        (fixture / 'repositories.csv').write_text('name,url,branch,enabled\nexisting,https://example.invalid/sde-profile.git,,true\n')
        (fixture / 'bin').mkdir()
        # Presence check only; any unexpected extension execution must fail.
        (fixture / 'bin/codium').symlink_to('/usr/bin/false')
        sudo = fixture / 'bin/sudo'
        sudo.write_text('#!/bin/sh\nprintf called > "$HOME/unexpected-sudo"\nexit 99\n')
        sudo.chmod(0o755)
        foreign = fixture / 'foreign-repository'
        subprocess.run(['/usr/bin/git', 'init', '-q', str(foreign)], check=True, capture_output=True)
        assert foreign.stat().st_uid == os.geteuid() == 0, 'Foreign fixture must be root-owned'
        home = fixture / 'home'
        home.mkdir()
        os.chown(home, 65534, 65534)
        home.chmod(0o700)
        env = {'HOME': str(home), 'USER': 'nobody', 'LOGNAME': 'nobody',
               'PATH': f'{fixture / "bin"}:/usr/bin:/bin', 'LANG': 'C.UTF-8',
               'GIT_CONFIG_NOSYSTEM': '1'}

        def student():
            os.setgroups([])
            os.setgid(65534)
            os.setuid(65534)

        def run(*args):
            return subprocess.run(args, cwd=home, env=env, preexec_fn=student,
                                  check=True, capture_output=True, text=True)

        run('/usr/bin/git', 'config', '--global', 'user.name', 'Synthetic Student')
        run('/usr/bin/git', 'config', '--global', 'user.email', 'student@example.invalid')
        run('/usr/bin/git', 'config', '--global', 'init.defaultBranch', 'student-choice')
        run('/usr/bin/git', 'config', '--global', 'fetch.prune', 'no')
        gitconfig = home / '.gitconfig'
        before_git = gitconfig.read_bytes()
        # All fixture data is created by the real non-root account.
        run('/bin/bash', '-c', 'mkdir -p "$HOME/Development/existing" "$HOME/.config/VSCodium/User"; printf "student-project-bytes\\n" > "$HOME/Development/existing/project.txt"')
        project = home / 'Development/existing/project.txt'
        before_project = project.read_bytes()
        settings = home / '.config/VSCodium/User/settings.json'
        # Write through the account to retain its ownership.
        initial = '{"editor.fontSize":19,"editor.formatOnSave":false,"sde.fixture":"keep-user-value"}\n'
        run('/usr/bin/python3', '-c', 'import pathlib,sys;pathlib.Path(sys.argv[1]).write_text(sys.argv[2])', str(settings), initial)
        before_settings = settings.read_bytes()
        for attempt in range(2):  # Same profile phase used after Install and Repair.
            output = run('/bin/bash', str(script)).stdout
            assert 'User configuration complete' in output
            assert project.read_bytes() == before_project
            assert gitconfig.read_bytes() == before_git
            assert settings.read_bytes() == before_settings
            assert json.loads(settings.read_text()) == json.loads(initial)
            assert not (ROOT / 'transaction.json').exists()
            if attempt == 0:
                assert not list(settings.parent.glob('settings.json.pre-skyview-v*.bak'))
        # JSONC comments and existing bytes survive without a settings writer.
        jsonc = '// retained comment\n{"editor.fontSize":21}\n'
        run('/usr/bin/python3', '-c', 'import pathlib,sys;pathlib.Path(sys.argv[1]).write_text(sys.argv[2])', str(settings), jsonc)
        result = run('/bin/bash', str(script))
        assert settings.read_bytes() == jsonc.encode()
        assert 'preferences are preserved' in result.stdout + result.stderr
        assert project.read_bytes() == before_project
        assert gitconfig.read_bytes() == before_git
        for missing in (False, True):
            run('/usr/bin/python3', '-c', 'import pathlib,sys;p=pathlib.Path(sys.argv[1]);p.unlink() if sys.argv[2] == "missing" else p.write_bytes(b"")', str(settings), 'missing' if missing else 'empty')
            run('/bin/bash', str(script))
            if missing:
                assert not settings.exists()
            else:
                assert settings.read_bytes() == b''
            assert project.read_bytes() == before_project
            assert gitconfig.read_bytes() == before_git
        for key, expected in [('user.name', 'Synthetic Student'), ('user.email', 'student@example.invalid'),
                              ('init.defaultBranch', 'student-choice'), ('fetch.prune', 'no')]:
            assert run('/usr/bin/git', 'config', '--global', key).stdout.strip() == expected
        assert gitconfig.read_bytes() == before_git
        unset = subprocess.run(['/usr/bin/git', 'config', '--global', '--get', 'pull.ff'], cwd=home,
                               env=env, preexec_fn=student, capture_output=True)
        assert unset.returncode == 1 and unset.stdout == b''
        # Actual frozen-mode worker, including the Python coordination reexec.
        marker_id = 'frozen-input-keep-existing'
        marker = home / 'Development' / marker_id
        run('/usr/bin/python3', '-c', 'import pathlib,sys;p=pathlib.Path(sys.argv[1]);p.mkdir();(p/"keep.txt").write_text("keep frozen fixture")', str(marker))
        frozen = json.dumps(dict(schema=1, projects=[dict(projectId=marker_id, url='https://example.invalid/must-not-clone', branch=None)]), separators=(',', ':'))
        for body in ('{"schema":1,"projects":[]}', frozen):
            result = subprocess.run(['/bin/bash', str(script), '--frozen-projects'], cwd=home, env=env,
                                    preexec_fn=student, input=body, text=True, capture_output=True)
            assert result.returncode == 0, result.stdout + result.stderr
        assert marker_id in result.stdout + result.stderr, 'Frozen project list was not used'
        assert (marker / 'keep.txt').read_text() == 'keep frozen fixture'
        assert not settings.exists()
        assert gitconfig.read_bytes() == before_git
        bad = subprocess.run(['/bin/bash', str(script), '--frozen-projects'], cwd=home, env=env,
                             preexec_fn=student, input='{"schema":1,"projects":[],"root":"/tmp/unreviewed"}', text=True, capture_output=True)
        assert bad.returncode != 0 and 'reviewed project list' in bad.stderr
        assert not settings.exists() and project.read_bytes() == before_project
        assert not (ROOT / 'transaction.json').exists()
        print('SDE_FROZEN_PROFILE_PROJECTS_LINUX_OK')
        source = home / 'worktree source'
        linked = home / 'linked worktree'
        run('/usr/bin/git', 'init', '-q', str(source))
        run('/usr/bin/git', '-C', str(source), '-c', 'commit.gpgsign=false', 'commit', '-qm', 'fixture', '--allow-empty')
        run('/usr/bin/git', '-C', str(source), 'worktree', 'add', '-qb', 'student-worktree', str(linked))
        run('/usr/bin/python3', '-c', 'import pathlib,sys;pathlib.Path(sys.argv[1]).write_text("keep student work")', str(linked / 'uncommitted.txt'))
        before_config = (source / '.git/config').read_bytes()
        before_dirty = (linked / 'uncommitted.txt').read_bytes()
        helper = fixture / 'lib/project_location.py'
        for path in (source, linked):
            value = json.loads(run('/usr/bin/python3', str(helper), '--json', str(path)).stdout)
            assert value['status'] == 'verified', value
        # Establish a real negative control under the fixture's own trust policy.
        # Hosted system config may intentionally trust foreign repositories.
        control = subprocess.run(['/usr/bin/git', '-C', str(foreign), 'rev-parse', '--show-toplevel'],
                                 cwd=home, env=env, preexec_fn=student, capture_output=True, text=True)
        assert control.returncode != 0 and 'dubious ownership' in control.stderr.lower(), 'Foreign Git negative control did not refuse ownership'
        refused = json.loads(run('/usr/bin/python3', str(helper), '--json', str(foreign)).stdout)
        assert refused['status'] == 'incomplete', 'Git ownership/trust refusal was bypassed'
        # Synthetic account only: exercise actual installed native observation,
        # then its production validator adapter against a saved linked worktree.
        probe = r"""
import json, os, pathlib, subprocess, sys
sys.path.insert(0, sys.argv[1])
import project_references as refs
home = pathlib.Path.home()
first = refs.observe()
assert first['status'] == 'notSaved', first
assert first['workspace'] == str(home / 'Development'), first
workspace = home / 'chosen workspace'
workspace.mkdir()
config = home / 'validation-repositories.csv'
config.write_text('name,url,branch,enabled\nCourse,https://example.invalid/course,,true\n')
base = home
for part in ('.local', 'share', 'org.skyviewrobotics.devsetup', 'project-locations'):
    base = base / part
    base.mkdir(mode=0o700, exist_ok=True)
record = base / 'references.json'
value = dict(schema=1, platform='linux', revision=1, workspace=str(workspace),
             projects=[dict(projectId='Course',path=sys.argv[2])])
with os.fdopen(os.open(record, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), 'w') as out:
    json.dump(value, out)
assert refs.observe()['status'] == 'saved'
assert [s for s, _ in refs.checks(config)] == ['PASS', 'PASS']
blocked = subprocess.run(['/bin/bash', sys.argv[3]], capture_output=True, text=True)
assert blocked.returncode == 75 and 'cannot use your saved workspace' in blocked.stderr, (blocked.returncode, blocked.stderr)
blocked = subprocess.run(['/bin/bash', sys.argv[4]], capture_output=True, text=True)
assert blocked.returncode == 75 and 'cannot use your saved workspace' in blocked.stderr, (blocked.returncode, blocked.stderr)
assert not (home / 'unexpected-sudo').exists()
assert not (workspace / 'Course').exists()
profile_only = subprocess.run(['/bin/bash', sys.argv[3], '--profile-only'], capture_output=True, text=True)
assert profile_only.returncode == 0, profile_only.stdout + profile_only.stderr
assert not (workspace / 'Course').exists()
assert not (home / 'unexpected-sudo').exists()
assert refs.observe()['status'] == 'saved'
print('SDE_SAVED_LOCATION_PROFILE_ONLY_LINUX_OK')
value['revision'] = 2
value['projects'][0]['path'] = str(home / 'disconnected course')
record.write_text(json.dumps(value))
assert [s for s, _ in refs.checks(config)] == ['PASS', 'FAIL']
assert not (home / 'disconnected course').exists()
assert not (workspace / 'Course').exists()
print('SDE_LEGACY_SETUP_REFERENCE_GUARD_LINUX_OK')
print('SDE_SAVED_PROJECT_VALIDATION_STANDARD_USER_LINUX_OK')
"""
        verified = run('/usr/bin/python3', '-c', probe, str(fixture / 'lib'), str(linked), str(script), str(fixture / 'Install-SkyviewStudentDev.sh')).stdout
        assert 'SDE_SAVED_PROJECT_VALIDATION_STANDARD_USER_LINUX_OK' in verified
        print(verified.strip())
        assert (source / '.git/config').read_bytes() == before_config
        assert (linked / 'uncommitted.txt').read_bytes() == before_dirty
        assert gitconfig.read_bytes() == before_git
        print('SDE_PROJECT_WORKTREE_STANDARD_USER_LINUX_OK')
        assert not (ROOT / 'transaction.json').exists()
    print('SDE_PROFILE_PRESERVATION_LINUX_OK: real non-root profile; project/Git bytes, strict JSON/JSONC, empty and absent settings retained')


if __name__ == '__main__':
    main()
