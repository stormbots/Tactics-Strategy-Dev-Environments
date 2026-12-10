"""Read-only validator adapter for the fixed native account-preference protocol.

No storage-root reconstruction, saved-file reads, Save or operation authority.
"""
import csv
import io
import json
from pathlib import Path
import re
import sys
import unicodedata
from editor_location import normal_user, query
import project_location

KEYS = ('schema', 'status', 'source', 'reason', 'revision', 'fingerprint', 'workspace', 'projects')
UNAVAILABLE = ('normalUserRequired', 'unsupportedPath', 'storageUnavailable', 'invalidRecord', 'changed')


def unavailable(reason='storageUnavailable'):
    return dict(zip(KEYS, (1, 'unavailable', 'unavailable', reason, None, None, None, [])))


def project_id(value):
    return isinstance(value, str) and re.fullmatch(r'[A-Za-z0-9_-][A-Za-z0-9._-]{0,127}', value) is not None


def path(value):
    if not isinstance(value, str) or not value or len(value.encode('utf-8')) > 4096:
        return False
    if any(unicodedata.category(c) == 'Cc' or c == '|' or '\u202a' <= c <= '\u202e' or '\u2066' <= c <= '\u2069' for c in value):
        return False
    return value == '/' or (value.startswith('/') and all(p not in ('', '.', '..') for p in value[1:].split('/')))


def decode(probe):
    try:
        if not isinstance(probe.text, str) or len(probe.text.encode('utf-8')) > 32768:
            raise ValueError('size')
        value = json.loads(probe.text)
        # The fixed native producer serializes these structs canonically. Exact
        # round-trip also rejects duplicate keys, escapes, extra text and fields.
        if tuple(value) != KEYS or json.dumps(value, ensure_ascii=False, separators=(',', ':')) != probe.text:
            raise ValueError('wire')
        if type(value['schema']) is not int or value['schema'] != 1 or not isinstance(value['projects'], list):
            raise ValueError('schema')
        status = value['status']
        if status == 'unavailable':
            if probe.code != 75 or value['reason'] not in UNAVAILABLE or value != unavailable(value['reason']):
                raise ValueError('unavailable')
        elif status == 'notSaved':
            if (probe.code != 0 or value['source'] != 'defaultProposal' or value['reason'] != 'notSaved'
                    or value['revision'] is not None or value['fingerprint'] is not None or value['projects'] or not path(value['workspace'])):
                raise ValueError('default')
        elif status == 'saved':
            if (probe.code != 0 or value['source'] != 'savedReference' or value['reason'] != 'saved'
                    or type(value['revision']) is not int or not 1 <= value['revision'] <= 9007199254740991
                    or not isinstance(value['fingerprint'], str) or re.fullmatch('[0-9a-f]{64}', value['fingerprint']) is None
                    or not path(value['workspace']) or len(value['projects']) > 64):
                raise ValueError('saved')
            seen = set()
            for binding in value['projects']:
                if (not isinstance(binding, dict) or tuple(binding) != ('projectId', 'path')
                        or not project_id(binding['projectId']) or binding['projectId'] in seen or not path(binding['path'])):
                    raise ValueError('binding')
                seen.add(binding['projectId'])
        else:
            raise ValueError('status')
        return value
    except (ValueError, TypeError, KeyError, UnicodeError):
        return unavailable()


def observe(run=query):
    if not normal_user():
        return unavailable('normalUserRequired')
    return decode(run(['/usr/bin/skyview-dev-setup', '--project-preferences-json'], 6))


def project_path(value, name):
    if not project_id(name) or value['status'] not in ('saved', 'notSaved'):
        return None
    for binding in value['projects']:
        if binding['projectId'] == name:
            return binding['path']
    joined = value['workspace'].rstrip('/') + '/' + name
    return joined if path(joined) else None


def workspace_available(location):
    try:
        folder = Path(location)
        if not path(location) or any(p.is_symlink() or not p.is_dir() for p in (folder, *folder.parents)):
            return False
        next(folder.iterdir(), None)  # Read access, no recursive scan.
        return True
    except (OSError, ValueError):
        return False


def configured_names(config):
    try:
        try:
            with open(config, 'rb') as stream:
                raw = stream.read(65537)
        except FileNotFoundError:
            raw = b'name,url,branch,enabled\n'
        if len(raw) > 65536:
            raise ValueError('config size')
        reader = csv.DictReader(io.StringIO(raw.decode('utf-8-sig')), strict=True)
        if reader.fieldnames != ['name', 'url', 'branch', 'enabled']:
            raise ValueError('config header')
        names = []
        for index, row in enumerate(reader):
            if index >= 256 or None in row:
                raise ValueError('config rows')
            if row['name'] and row['enabled'].lower() in ('1', 'true', 'yes', 'y'):
                names.append(row['name'])
        return names
    except (OSError, UnicodeError, csv.Error, AttributeError, KeyError) as error:
        raise ValueError('config unavailable') from error


def checks(config, collect=observe, inspect_project=project_location.inspect):
    value = collect()
    result = []
    known = value['status'] in ('saved', 'notSaved')
    available = known and workspace_available(value['workspace'])
    result.append(('PASS' if available else 'FAIL',
                   'Development workspace is available.' if available else
                   'SDE could not check your workspace folder. Check the drive and folder access. Your saved choice has not been changed.'))
    try:
        names = configured_names(config)
    except ValueError:
        names = []
        result.append(('FAIL', 'SDE could not read the configured project list. Create a support report.'))
    for name in names:
        location = project_path(value, name)
        passed = location is not None and workspace_available(location) and inspect_project(location)['status'] == 'verified'
        message = (f'Configured repository working folder verified: {name}' if passed else
                   f'SDE could not check the project folder for {name}. Review its saved location and Git access. Your files have not been changed.' if project_id(name) else
                   'SDE could not read a configured project name. Create a support report.')
        result.append(('PASS' if passed else 'FAIL', message))
    if collect() != value:
        result = [('FAIL', 'Your workspace choice changed during the check. Check again to get current results.') for _ in result]
    return result


class SetupUnavailable(Exception):
    pass


def setup_default(collect=observe):
    """Read-only prerequisite. This does not approve setup or freeze a location."""
    value = collect()
    if value['status'] == 'saved':
        raise SetupUnavailable('This setup path cannot use your saved workspace yet. Your saved choice has been kept. Open SDE and create a support report before trying setup again.')
    if value['status'] != 'notSaved' and value['reason'] == 'normalUserRequired':
        raise SetupUnavailable('Run workspace setup without administrator privileges. Open SDE from your normal account.')
    if value['status'] != 'notSaved':
        raise SetupUnavailable('SDE could not read your workspace choice. Check access to your account files and create a support report. This profile step has not changed your workspace or editor.')
    return value['workspace']


if __name__ == '__main__':
    if sys.argv[1:] == ['--setup-default']:
        try:
            print(setup_default())
        except SetupUnavailable as error:
            print(f'SKYVIEW_EVENT|error|profile|{error}', file=sys.stderr)
            raise SystemExit(75)
        raise SystemExit(0)
    if len(sys.argv) != 3 or sys.argv[1] != '--validate-config':
        raise SystemExit(2)
    results = checks(sys.argv[2])
    for status, message in results:
        print(f'SKYVIEW_EVENT|validation|{status}|{message}')
    raise SystemExit(0 if all(status == 'PASS' for status, _ in results) else 1)
