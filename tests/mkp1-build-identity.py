#!/usr/bin/env python3
"""Run the real Kobo entrypoint with stubbed Git/container boundaries, no builds."""
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]


class BuildIdentity(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        for name in ('mainline', 'lib', 'bin', 'out/mainline/modules'):
            (self.root / name).mkdir(parents=True)
        for name in ('mainline/mkp1.sh', 'lib/common.sh'):
            shutil.copy2(ROOT / name, self.root / name)
        (self.root / 'VERSION').write_text('1.0.0\n')
        (self.root / 'out/rootfs.tar').touch()
        (self.root / 'lib/docker.sh').write_text('''
require_docker() { printf 'checked\\n' >>"$TEST_DOCKER_LOG"; }
container_image_exists() { return 0; }
in_container() { printf '%s\\n' "$@" >"$TEST_CONTAINER_ARGS"; }
''')
        git = self.root / 'bin/git'
        git.write_text('''#!/bin/sh
printf '%s\\n' "$*" >>"$TEST_GIT_LOG"
[ "$1" = -C ] || exit 90
shift 2
[ "$1" != "${TEST_GIT_FAIL:-}" ] || exit 1
case "$1" in
rev-list) printf '%s\\n' "${TEST_GIT_COUNT:-321}" ;;
rev-parse) printf '%s\\n' "${TEST_GIT_COMMIT:-abcdef123456}" ;;
status) printf '%s' "${TEST_GIT_STATUS:-}" ;;
*) exit 91 ;;
esac
''')
        git.chmod(0o755)
        self.env = dict(os.environ)
        for name in ('P1_BUILD_NUMBER', 'P1_COMMIT'):
            self.env.pop(name, None)
        self.env.update(PATH=str(self.root / 'bin') + os.pathsep + os.defpath,
                        TEST_GIT_LOG=str(self.root / 'git.log'),
                        TEST_DOCKER_LOG=str(self.root / 'docker.log'),
                        TEST_CONTAINER_ARGS=str(self.root / 'container.args'))

    def run_entrypoint(self, overrides=None, args=('--release',)):
        for name in ('git.log', 'docker.log', 'container.args'):
            (self.root / name).unlink(missing_ok=True)
        return subprocess.run(['/bin/bash', str(self.root / 'mainline/mkp1.sh'), *args],
                              env=dict(self.env, **(overrides or {})),
                              cwd=self.root, capture_output=True, text=True)

    def assert_identity(self, result, build, commit):
        self.assertEqual(result.returncode, 0, result.stderr)
        args = (self.root / 'container.args').read_text().splitlines()
        self.assertIn('P1_BUILD_NUMBER=' + build, args)
        self.assertIn('P1_COMMIT=' + commit, args)
        self.assertIn('P1_RELEASE_BUILD=1', args)
        self.assertEqual(args[-1], '/repo/scripts/in-container/build-p1-image.sh')

    def assert_refused(self, result, message):
        self.assertNotEqual(result.returncode, 0, result.stderr)
        self.assertIn(message, result.stderr)
        self.assertFalse((self.root / 'docker.log').exists())
        self.assertFalse((self.root / 'container.args').exists())

    def test_source_export_uses_explicit_identity_without_git(self):
        for commit in ('abcdef1', 'a' * 40, 'b' * 64, 'abcdef123456-dirty'):
            with self.subTest(commit=commit):
                result = self.run_entrypoint(dict(P1_BUILD_NUMBER='123', P1_COMMIT=commit))
                self.assert_identity(result, '123', commit)
                self.assertFalse((self.root / 'git.log').exists())
        self.assertFalse((self.root / '.git').exists())

    def test_source_export_without_identity_refuses_before_docker(self):
        self.assert_refused(self.run_entrypoint(), 'source-only builds require')
        self.assertFalse((self.root / 'git.log').exists())

    def test_partial_or_empty_overrides_never_fall_back_to_git(self):
        (self.root / '.git').mkdir()
        for values in (dict(P1_BUILD_NUMBER='123'), dict(P1_COMMIT='abcdef1'),
                       dict(P1_BUILD_NUMBER='', P1_COMMIT='abcdef1'),
                       dict(P1_BUILD_NUMBER='123', P1_COMMIT=''),
                       dict(P1_BUILD_NUMBER='', P1_COMMIT='')):
            with self.subTest(values=values):
                self.assert_refused(self.run_entrypoint(values), 'set both')
                self.assertFalse((self.root / 'git.log').exists())

    def test_invalid_build_numbers_refuse_before_docker(self):
        for build in ('0', '-1', '+1', '01', '1.2', '123\n', '1 2', 'unknown', '$(touch injected)'):
            with self.subTest(build=build):
                self.assert_refused(self.run_entrypoint(dict(P1_BUILD_NUMBER=build, P1_COMMIT='abcdef1')),
                                    'P1_BUILD_NUMBER must be')
        self.assertFalse((self.root / 'injected').exists())

    def test_invalid_commits_refuse_before_docker(self):
        for commit in ('unknown', 'main', 'abcdef', 'a' * 65, 'ABCDEF1',
                       'abcdefg', 'abcdef1\n', 'abcdef1 extra', 'abcdef1-dirty-extra',
                       '$(touch injected)', '`touch injected`', 'abcdef1"'):
            with self.subTest(commit=commit):
                self.assert_refused(self.run_entrypoint(dict(P1_BUILD_NUMBER='123', P1_COMMIT=commit)),
                                    'P1_COMMIT must be')
        self.assertFalse((self.root / 'injected').exists())

    def test_git_default_preserves_count_revision_and_dirty_state(self):
        (self.root / '.git').mkdir()
        for status, suffix in (('', ''), (' M firmware.c\n', '-dirty')):
            with self.subTest(status=status):
                result = self.run_entrypoint(dict(TEST_GIT_STATUS=status))
                self.assert_identity(result, '321', 'abcdef123456' + suffix)
                commands = (self.root / 'git.log').read_text()
                self.assertIn('rev-list --count HEAD', commands)
                self.assertIn('rev-parse --short HEAD', commands)
                self.assertIn('status --porcelain --untracked-files=no', commands)

    def test_worktree_git_file_retains_default_identity(self):
        (self.root / '.git').write_text('gitdir: fixture worktree')
        self.assert_identity(self.run_entrypoint(), '321', 'abcdef123456')

    def test_explicit_identity_takes_precedence_in_git_checkout(self):
        (self.root / '.git').mkdir()
        result = self.run_entrypoint(dict(P1_BUILD_NUMBER='456', P1_COMMIT='1234567-dirty'))
        self.assert_identity(result, '456', '1234567-dirty')
        self.assertFalse((self.root / 'git.log').exists())

    def test_git_failures_and_invalid_results_never_invent_identity(self):
        (self.root / '.git').mkdir()
        for command, message in (('rev-list', 'could not count commits'),
                                 ('rev-parse', 'could not read the source commit'),
                                 ('status', 'could not read source status')):
            with self.subTest(command=command):
                self.assert_refused(self.run_entrypoint(dict(TEST_GIT_FAIL=command)), message)
        for values, message in ((dict(TEST_GIT_COUNT='0'), 'P1_BUILD_NUMBER must be'),
                                (dict(TEST_GIT_COMMIT='unknown'), 'P1_COMMIT must be')):
            self.assert_refused(self.run_entrypoint(values), message)

    def test_help_does_not_require_identity_or_docker(self):
        result = self.run_entrypoint(args=('--help',))
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn('P1_BUILD_NUMBER', result.stdout)
        self.assertFalse((self.root / 'docker.log').exists())
        self.assertFalse((self.root / 'git.log').exists())


if __name__ == '__main__':
    unittest.main()
