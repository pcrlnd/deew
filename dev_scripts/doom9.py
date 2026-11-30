#!/usr/bin/env python3
import argparse
import os
import re
import sys
from hashlib import md5

import telegram

def flag(value):
    return str(value).lower() == 'true'


def build_message(args):
    """The paragraphs of the components built in this run, in the forum's format."""
    parts = []
    if args.cli:
        parts.append(telegram.cli_paragraph(args.version, args.changelog))
    if args.gui_web:
        parts.append(telegram.gui_paragraph(args.gui_version, args.changelog))
    parts = [p for p in parts if p]
    if not parts:
        sys.exit('No changelog paragraph found for the built components')
    changelog = '\n\n'.join(parts) + '\n'
    changelog = changelog.replace('# deew', 'deew').replace('`', '"').replace('\\\n', '\n')
    return f'[code]{changelog}[/code]'


def main():
    p = argparse.ArgumentParser()
    p.add_argument('password')
    p.add_argument('--version', default=os.environ.get('VERSION', ''), help='CLI version')
    p.add_argument('--gui-version', default=os.environ.get('GUI_VERSION', ''))
    p.add_argument('--cli', type=flag, default=flag(os.environ.get('CLI', 'true')))
    p.add_argument('--gui-web', type=flag, default=flag(os.environ.get('GUI_WEB', 'false')))
    p.add_argument('--changelog', default='changelog.md')
    p.add_argument('--dry-run', action='store_true', help='print the message, do not log in')
    args = p.parse_args()

    changelog = build_message(args)
    if args.dry_run:
        print(changelog)
        return

    import requests

    password = args.password
    md5_ = md5(password.encode()).hexdigest()

    session = requests.Session()

    data = {
        'vb_login_username': 'pcroland',
        'vb_login_md5password': md5_,
        'vb_login_md5password_utf': md5_,
        'do': 'login'
    }

    session.headers = {'User-Agent': 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/104.0.0.0 Safari/537.36'}

    session.post('https://forum.doom9.org/login.php?do=login', data=data)

    r = session.get('https://forum.doom9.org')
    if 'You last visited' in r.text: print('Succesful login.')

    token = re.search(r'.+SECURITYTOKEN = "(.+)"', r.text)[1]

    # post changelog
    print('Posting changelog...')
    session.headers = {
        'Accept': '*/*',
        'Accept-Language': 'hu-HU,hu;q=0.9,en-GB;q=0.8,en;q=0.7,en-US;q=0.6',
        'Connection': 'keep-alive',
        'Content-Type': 'application/x-www-form-urlencoded; charset=UTF-8',
        'DNT': '1',
        'Origin': 'https://forum.doom9.org',
        'Referer': 'https://forum.doom9.org/showthread.php?p=1973688',
        'User-Agent': 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/104.0.0.0 Safari/537.36',
        'X-Requested-With': 'XMLHttpRequest',
    }

    data = {
        'securitytoken': token,
        'ajax': '1',
        'ajax_lastpost': '1661462239',
        'message': changelog,
        'wysiwyg': '0',
        'styleid': '0',
        'signature': '1',
        'fromquickreply': '1',
        's': '',
        'securitytoken': token,
        'do': 'postreply',
        't': '184175',
        'p': 'who cares',
        'specifiedpost': '0',
        'parseurl': '1',
        'loggedinuser': '219960',
    }

    session.post('https://forum.doom9.org/newreply.php?do=postreply&t=184175', data=data)

if __name__ == '__main__':
    main()
