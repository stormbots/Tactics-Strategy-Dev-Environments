"""Bounded frozen project data for the ordinary-user profile phase; no authority."""
import base64
import json
import sys
import unicodedata
from editor_location import normal_user
from project_references import project_id

MAX_INPUT = 262144
ERROR = 'SDE could not read the reviewed project list. Return to SDE and review setup again.'


class InvalidProjects(ValueError):
    pass


def decode(raw):
    try:
        if not isinstance(raw, bytes) or not raw or len(raw) > MAX_INPUT:
            raise ValueError('size')
        text = raw.decode('utf-8')
        value = json.loads(text)
        if (not isinstance(value, dict) or tuple(value) != ('schema', 'projects')
                or type(value['schema']) is not int or value['schema'] != 1
                or not isinstance(value['projects'], list) or len(value['projects']) > 256
                or json.dumps(value, ensure_ascii=False, separators=(',', ':')) != text):
            raise ValueError('schema')
        seen = set()
        for row in value['projects']:
            if (not isinstance(row, dict) or tuple(row) != ('projectId', 'url', 'branch')
                    or not project_id(row['projectId']) or row['projectId'] in seen
                    or not isinstance(row['url'], str) or not row['url'].startswith(('https://', 'git@'))
                    or (row['branch'] is not None and not isinstance(row['branch'], str))):
                raise ValueError('row')
            if any(unicodedata.category(c) == 'Cc' for field in (row['url'], row['branch'] or '') for c in field):
                raise ValueError('control')
            seen.add(row['projectId'])
        return value['projects']
    except (ValueError, TypeError, KeyError, UnicodeError, AttributeError) as error:
        raise InvalidProjects(ERROR) from error


def shell_rows(projects):
    # IDs and base64 never contain our separator. Values remain literal data;
    # callers decode to quoted arguments, never source/eval a returned string.
    encode = lambda text: base64.b64encode(text.encode('utf-8')).decode('ascii')
    return '\n'.join(row['projectId'] + '|' + encode(row['url']) + '|' + encode(row['branch'] or '')
                     for row in projects)


if __name__ == '__main__':
    try:
        if sys.argv[1:] != ['--frozen'] or not normal_user():
            raise InvalidProjects(ERROR)
        rows = decode(sys.stdin.buffer.read(MAX_INPUT + 1))
        sys.stdout.write(shell_rows(rows))
    except InvalidProjects:
        print('SKYVIEW_EVENT|error|profile|' + ERROR, file=sys.stderr)
        raise SystemExit(75)
