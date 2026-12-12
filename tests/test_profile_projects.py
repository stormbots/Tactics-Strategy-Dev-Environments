"""Frozen data interoperability and actual inert profile-worker boundaries."""
import base64
import json
import os
import shutil
import subprocess
import tempfile
from pathlib import Path
import sys
import unittest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'linux/lib'))
import profile_projects as frozen


class ProfileInput(unittest.TestCase):
    def test_shared_vectors_match_exact_normalized_data_and_base64_values(self):
        fixture = json.loads((ROOT / 'tests/fixtures/profile-project-input.json').read_text())
        for case in fixture['valid']:
            if case['platform'] != 'linux':
                continue
            with self.subTest(case=case['name']):
                rows = frozen.decode(case['wire'].encode())
                self.assertEqual(rows, case['projects'])
                encoded = frozen.shell_rows(rows).splitlines()
                self.assertEqual(len(encoded), len(rows))
                for line, row in zip(encoded, rows):
                    name, url, branch = line.split('|')
                    self.assertEqual(name, row['projectId'])
                    self.assertEqual(base64.b64decode(url).decode(), row['url'])
                    self.assertEqual(base64.b64decode(branch).decode(), row['branch'] or '')
        for case in fixture['invalid']:
            with self.subTest(case=case['name']):
                with self.assertRaises(frozen.InvalidProjects):
                    frozen.decode(case['wire'].encode())

    def test_oversized_invalid_encoding_and_project_count_are_not_partial_lists(self):
        for raw in (b'x' * (frozen.MAX_INPUT + 1), b'\xff', b'',
                    json.dumps(dict(schema=1, projects=[dict(projectId='Course', url='https://example.test', branch=None)] * 257), separators=(',', ':')).encode()):
            with self.assertRaises(frozen.InvalidProjects):
                frozen.decode(raw)

    @unittest.skipIf(os.geteuid() == 0, 'Ordinary account boundary covered separately on native runners')
    def test_profile_only_never_reads_a_workspace_or_project_list_and_never_clones(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / 'lib').mkdir()
            home = root / 'home'; home.mkdir()
            script = root / 'Configure-SkyviewUser.sh'
            shutil.copyfile(ROOT / 'linux/Configure-SkyviewUser.sh', script)
            (root / 'lib/coordination.sh').write_text('skyview_coordinate() { :; }\n')
            (root / 'lib/common.sh').write_text('die() { exit 1; }\nevent() { :; }\nlog() { :; }\ninstall_codium_extensions_for_user() { touch "$HOME/extension-step"; }\n')
            (root / 'lib/project_references.py').write_text('raise RuntimeError("unexpected workspace lookup")\n')
            (root / 'lib/profile_projects.py').write_text('raise RuntimeError("unexpected project input")\n')
            (root / 'repositories.csv').write_text('must not be read')
            environment = dict(os.environ, HOME=str(home))
            result = subprocess.run(['/bin/bash', str(script), '--profile-only'], env=environment,
                                    input='not a project list', text=True, capture_output=True)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            self.assertEqual([p.name for p in home.iterdir()], ['extension-step'])
            for args in (['--profile-only', '--frozen-projects'], ['--profile-only', '/tmp/other']):
                rejected = subprocess.run(['/bin/bash', str(script), *args], env=environment, capture_output=True)
                self.assertEqual(rejected.returncode, 64)

    @unittest.skipIf(os.geteuid() == 0, 'Ordinary-user profile boundary; native CI separately exercises a real student')
    def test_actual_frozen_profile_ignores_mutable_csv_and_rejects_input_before_writes(self):
        # Inert source/coordination/editor boundaries only. Actual profile bytes
        # and actual frozen decoder run; this is not a native admission proof.
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / 'lib').mkdir()
            home = root / 'home'; home.mkdir()
            source = root / 'Configure-SkyviewUser.sh'
            shutil.copyfile(ROOT / 'linux/Configure-SkyviewUser.sh', source)
            for name in ('profile_projects.py', 'editor_location.py'):
                shutil.copyfile(ROOT / 'linux/lib' / name, root / 'lib' / name)
            (root / 'lib/coordination.sh').write_text('skyview_coordinate() { :; }\n')
            (root / 'lib/common.sh').write_text('event() { :; }\nlog() { printf "%s\\n" "$*"; }\nwarn() { printf "%s\\n" "$*" >&2; }\ndie() { exit 1; }\ninstall_codium_extensions_for_user() { touch "$HOME/extension-step"; }\n')
            (root / 'lib/project_references.py').write_text('import os,re,sys\ndef project_id(value):\n return isinstance(value,str) and re.fullmatch(r"[A-Za-z0-9_-][A-Za-z0-9._-]{0,127}",value) is not None\nif __name__=="__main__":\n assert sys.argv[1:]==["--setup-default"]\n print(os.environ["SDE_TEST_WORKSPACE"])\n')
            (root / 'repositories.csv').write_text('invalid mutable policy must not be read\n')
            workspace = root / 'workspace'; workspace.mkdir()
            target = workspace / 'Frozen'; target.mkdir(); (target / 'keep.txt').write_text('keep work')
            (root / 'bin').mkdir()
            git = root / 'bin/git'
            git.write_text('#!/usr/bin/python3\nimport json,os,pathlib,sys\nsys.stdin.read()\nwith pathlib.Path(os.environ["HOME"],"clone-args.json").open("a") as out: out.write(json.dumps(sys.argv[1:])+"\\n")\n')
            git.chmod(0o755)
            env = dict(os.environ, HOME=str(home), PATH=str(root / 'bin')+':/usr/bin:/bin', SKYVIEW_ETC=str(root), SKYVIEW_LIB=str(root / 'lib'), SDE_TEST_WORKSPACE=str(workspace))
            wire = json.dumps(dict(schema=1, projects=[dict(projectId='Frozen', url='https://example.invalid/must-not-run', branch=None)]), separators=(',', ':'))
            result = subprocess.run(['/bin/bash', str(source), '--frozen-projects'], input=wire, env=env, text=True, capture_output=True)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            self.assertIn('Frozen', result.stdout + result.stderr)
            self.assertEqual((target / 'keep.txt').read_text(), 'keep work')
            self.assertTrue((home / 'extension-step').exists())
            self.assertFalse((home/'clone-args.json').exists())
            # File-mode LF/CRLF rows must preserve literal names/URLs/branches.
            for ending in ('\n','\r\n'):
                (root / 'repositories.csv').write_bytes(('name,url,branch,enabled'+ending+'Course-r,https://example.invalid/repository-r,r-branch,true'+ending+'Second-r,https://example.invalid/second-r,,true'+ending).encode())
                legacy = subprocess.run(['/bin/bash',str(source)],env=env,text=True,capture_output=True)
                self.assertEqual(legacy.returncode,0,legacy.stdout+legacy.stderr)
                calls=[json.loads(line) for line in (home/'clone-args.json').read_text().splitlines()]
                self.assertEqual(calls, [['clone','--branch','r-branch','--','https://example.invalid/repository-r',str(workspace/'Course-r')],['clone','--','https://example.invalid/second-r',str(workspace/'Second-r')]])
                (home/'clone-args.json').unlink()
                self.assertEqual((target/'keep.txt').read_text(),'keep work')
            (home / 'extension-step').unlink()
            absent = root / 'must-not-be-created'; env['SDE_TEST_WORKSPACE'] = str(absent)
            bad = subprocess.run(['/bin/bash', str(source), '--frozen-projects'], input='{"schema":1,"projects":[],"root":"/tmp/unreviewed"}', env=env, text=True, capture_output=True)
            self.assertNotEqual(bad.returncode, 0)
            self.assertIn('reviewed project list', bad.stderr)
            self.assertFalse(absent.exists())
            self.assertFalse((home / 'extension-step').exists())


if __name__ == '__main__':
    unittest.main()
