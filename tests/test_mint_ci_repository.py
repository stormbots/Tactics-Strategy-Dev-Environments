"""Exercise bounded CI transport changes without modifying host APT settings."""
import os
from pathlib import Path
import subprocess
import sys
import unittest

from mint_ci_repository import repository_bytes


class Repository(unittest.TestCase):
    source = b"deb http://packages.linuxmint.com zena main upstream import backport\n"

    def test_preserves_other_repositories_comments_and_line_endings(self):
        before = (b"# Default packages.linuxmint.com retained in comment\r\n" +
                  self.source.replace(b"\n", b"\r\n") +
                  b"deb http://archive.ubuntu.com/ubuntu noble main restricted universe multiverse\n" +
                  b"deb http://security.ubuntu.com/ubuntu/ noble-security main\n")
        expected = before.replace(b"deb http://packages.linuxmint.com", b"deb https://fastly.linuxmint.io")
        self.assertEqual(repository_bytes(before), expected)

    def test_upstream_zena_source_marker_is_preserved(self):
        # linuxmint/mint-upgrade-info@62711a5, wilma/official-package-repositories.list
        # defines Zena with this APT-ignored marker; the old parser rejected it.
        before = self.source.rstrip(b"\n") + b" #id:linuxmint_main\n"
        expected = before.replace(b"http://packages.linuxmint.com", b"https://fastly.linuxmint.io")
        self.assertEqual(repository_bytes(before), expected)
        self.assertEqual(repository_bytes(expected), expected)

    def test_source_marker_with_spacing_and_crlf_is_preserved(self):
        before = self.source.rstrip(b"\n") + b"\t #id:linuxmint_main \t\r\n"
        self.assertEqual(repository_bytes(before), before.replace(
            b"http://packages.linuxmint.com", b"https://fastly.linuxmint.io"))

    def test_idempotent_and_preserves_optional_trailing_slash(self):
        for uri in (b"http://packages.linuxmint.com", b"http://packages.linuxmint.com/"):
            before = self.source.replace(b"http://packages.linuxmint.com", uri)
            after = repository_bytes(before)
            self.assertEqual(repository_bytes(after), after)
            self.assertEqual(after, before.replace(b"http://packages.linuxmint.com", b"https://fastly.linuxmint.io"))

    def test_rejects_unexpected_sources_without_returning_partial_changes(self):
        for data in (b"", self.source * 2, b"# " + self.source,
                     self.source.replace(b"zena", b"wilma"),
                     self.source.replace(b" main", b" romeo main"),
                     self.source.replace(b"deb ", b"deb [trusted=yes] "),
                     self.source.replace(b".com ", b".com.evil.invalid "),
                     self.source.replace(b"http:", b"https:"),
                     self.source.rstrip(b"\n") + b" #unknown-marker\n",
                     b"#" * 65537):
            with self.subTest(data=data[:100]), self.assertRaises(ValueError):
                repository_bytes(data)

    def test_command_refuses_non_ci_before_opening_host_files(self):
        env = dict(os.environ, GITHUB_ACTIONS="false")
        result = subprocess.run([sys.executable, str(Path(__file__).with_name("mint_ci_repository.py"))],
                                env=env, capture_output=True, text=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("Disposable root CI container required", result.stderr)

    def test_both_native_fixtures_configure_before_normal_apt_authentication(self):
        for name in ("Test-LinuxSelfUpdateCI.sh", "Test-MintUatPairCI.sh"):
            text = Path(__file__).with_name(name).read_text()
            self.assertIn("python3 -I /work/tests/mint_ci_repository.py\napt-get update", text)
            self.assertNotIn("--allow-unauthenticated", text)



class MintImageTransport(unittest.TestCase):
    """Actual Bash control flow, inert curl/GPG/hash/native boundaries only.

    This does not authenticate real upstream bytes; required native CI still
    verifies the actual signatures/hash and runs the real Mint fixture.
    """
    def run_fixture(self, mode):
        import json
        import tempfile
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            bindir = root / 'bin'; bindir.mkdir()
            worker = bindir / 'worker'
            worker.write_text(r"""#!/usr/bin/python3
import json,os,pathlib,sys
name=pathlib.Path(sys.argv[0]).name
args=sys.argv[1:]; mode=os.environ['MINT_TRANSPORT_FIXTURE_MODE']
with pathlib.Path(os.environ['MINT_TRANSPORT_FIXTURE_LOG']).open('a') as log:
 log.write(json.dumps([name,args])+"\n")
expected='45a835b5dddaf40e84d776549e0b19b3fbd49673b6cc6434ebddbfcd217df776'
if name=='curl':
 url=args[-3]; target=pathlib.Path(args[-1]); leaf=url.rsplit('/',1)[-1]
 allowed=('https://mirror.fcix.net/linuxmint-images/stable/22.3/', 'https://pub.linuxmint.io/stable/22.3/')
 assert url.startswith(allowed) and leaf in ('sha256sum.txt','sha256sum.txt.gpg','linuxmint-22.3-xfce-64bit.iso')
 first=url.startswith(allowed[0])
 fail=(mode=='all-transport' or
       (first and ((mode=='metadata-fallback' and leaf=='sha256sum.txt.gpg') or
                   (mode=='iso-fallback' and leaf.endswith('.iso')))))
 if fail:
  target.write_bytes(b'partial transport bytes'); sys.exit(28)
 body=(('0'*64 if mode=='wrong-pin' else expected)+' *linuxmint-22.3-xfce-64bit.iso\n').encode() if leaf=='sha256sum.txt' else (b'fixture signature' if leaf.endswith('.gpg') else b'complete synthetic image')
 target.write_bytes(body)
elif name=='gpg':
 if '--fingerprint' in args:
  print('fpr:::::::::'+('0'*40 if mode=='wrong-signer' else '27DEB15644C6B3CF3BD7D291300F846BA25BAE09')+':')
 if '--verify' in args:
  assert pathlib.Path(args[-2]).read_bytes()==b'fixture signature'
  sys.exit(1 if mode=='bad-signature' else 0)
elif name=='sha256sum':
 line=sys.stdin.read(); digest,target=line.strip().split('  ',1)
 assert digest==expected and pathlib.Path(target).read_bytes()==b'complete synthetic image'
 sys.exit(1 if mode=='bad-iso' else 0)
elif name=='sudo':
 # Stop at the first native installation boundary; never run host mutations.
 assert args==['apt-get','install','-y','p7zip-full','squashfs-tools']
 sys.exit(71)
else: raise AssertionError('Unexpected fixture command')
""")
            worker.chmod(0o755)
            for name in ('curl','gpg','sha256sum','sudo'):
                (bindir/name).symlink_to(worker)
            log = root/'calls.jsonl'
            env = dict(os.environ, PATH=str(bindir)+':/usr/bin:/bin',
                       GITHUB_ACTIONS='true', RUNNER_TEMP=str(root/'runner'),
                       MINT_TRANSPORT_FIXTURE_MODE=mode, MINT_TRANSPORT_FIXTURE_LOG=str(log))
            result = subprocess.run(['/bin/bash', str(Path(__file__).with_name('Prepare-MintNativeCI.sh'))],
                                    env=env, capture_output=True, text=True)
            calls = [json.loads(line) for line in log.read_text().splitlines()]
            return result, calls

    def test_metadata_pair_failover_rechecks_all_authentication_before_native_work(self):
        result, calls = self.run_fixture('metadata-fallback')
        self.assertEqual(result.returncode,71,result.stderr)
        urls=[args[-3] for name,args in calls if name=='curl']
        self.assertEqual([url.rsplit('/',1)[-1] for url in urls[:4]],
                         ['sha256sum.txt','sha256sum.txt.gpg','sha256sum.txt','sha256sum.txt.gpg'])
        self.assertTrue(all('pub.linuxmint.io' in url for url in urls[2:4]))
        names=[name for name,args in calls]
        self.assertLess(names.index('gpg'),names.index('sha256sum'))
        self.assertLess(names.index('sha256sum'),names.index('sudo'))

    def test_iso_transport_failover_discards_partial_bytes_and_keeps_hash_gate(self):
        result,calls=self.run_fixture('iso-fallback')
        self.assertEqual(result.returncode,71,result.stderr)
        transfers=[args for name,args in calls if name=='curl' and args[-3].endswith('.iso')]
        self.assertEqual(len(transfers),2)
        self.assertIn('mirror.fcix.net',transfers[0][-3]); self.assertIn('pub.linuxmint.io',transfers[1][-3])
        for args in transfers:
            self.assertEqual(args[args.index('--max-time')+1],'900')
            self.assertNotIn('--continue-at',args)
            self.assertEqual(args[args.index('--proto')+1],'=https')
            self.assertEqual(args[args.index('--proto-redir')+1],'=https')
        self.assertIn('sha256sum',[name for name,args in calls])

    def test_unavailable_metadata_cannot_reach_iso_or_native_work(self):
        result,calls=self.run_fixture('all-transport')
        self.assertNotEqual(result.returncode,0)
        self.assertEqual([name for name,args in calls],['curl','curl'])
        self.assertTrue(all(args[-3].endswith('/sha256sum.txt') for name,args in calls))

    def test_authentication_and_pin_failures_stop_without_mirror_retry_or_iso(self):
        for mode in ('bad-signature','wrong-signer','wrong-pin'):
            with self.subTest(mode=mode):
                result,calls=self.run_fixture(mode)
                self.assertNotEqual(result.returncode,0)
                transfers=[args for name,args in calls if name=='curl']
                self.assertEqual(len(transfers),2)
                self.assertFalse(any(args[-3].endswith('.iso') for args in transfers))
                self.assertNotIn('sudo',[name for name,args in calls])

    def test_invalid_image_hash_cannot_reach_extraction_or_native_work(self):
        result,calls=self.run_fixture('bad-iso')
        self.assertNotEqual(result.returncode,0)
        self.assertIn('sha256sum',[name for name,args in calls])
        self.assertNotIn('sudo',[name for name,args in calls])


if __name__ == "__main__":
    unittest.main()
