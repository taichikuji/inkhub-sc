#!/usr/bin/env python3
"""Exercise private catalogue paths and stock-compatible error reporting."""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

REPO=Path(__file__).resolve().parent.parent

class Catalogues(unittest.TestCase):
    def setUp(self):
        self.tmp=tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root=Path(self.tmp.name)/'InkHub test'
        (self.root/'bin').mkdir(parents=True)
        self.env=dict(os.environ,INKHUB_REMARKABLE_ROOT=str(self.root))
        self.stub('libra2-opds','printf "%s\\n" "$LIBRA2_OPDS_LAYOUT" "$LIBRA2_OPDS_CURL" "$@"\n')
    def stub(self,name,body):
        p=self.root/'bin'/name;p.write_text('#!/bin/sh\n'+body);p.chmod(0o700)
    def call(self,*args):
        return subprocess.run([REPO/'tools/remarkable-opds.sh',*map(str,args)],env=self.env,text=True,capture_output=True)
    def test_feed_and_nested_book_use_private_storage(self):
        for verb,relative in [('fetch','cache/opds/feed.xml'),('download','books/Test catalogue/A book.epub')]:
            dest=self.root/relative
            r=self.call(verb,'https://example.invalid/?a=two words&b=3',dest)
            self.assertEqual(r.returncode,0,r.stderr)
            self.assertEqual(r.stdout.splitlines(),[str(self.root/'opds.conf'),str(self.root/'bin/curl'),verb,'https://example.invalid/?a=two words&b=3',str(dest)])
    def test_rejects_outside_and_traversal(self):
        for dest in [self.root/'stock.epub',self.root/'books/../stock.epub',str(self.root)+'/books/./book.epub']:
            self.assertNotEqual(self.call('download','https://example.invalid',dest).returncode,0)
        self.assertFalse((self.root/'stock.epub').exists())
    def test_symlink_escape_does_not_create_outside_directory(self):
        outside=Path(self.tmp.name)/'stock';outside.mkdir()
        (self.root/'books').mkdir();(self.root/'books/escape').symlink_to(outside,target_is_directory=True)
        r=self.call('download','https://example.invalid',self.root/'books/escape/new/book.epub')
        self.assertNotEqual(r.returncode,0);self.assertFalse((outside/'new').exists())
    def test_symlinked_storage_is_refused(self):
        outside=Path(self.tmp.name)/'stock';outside.mkdir()
        (self.root/'books').symlink_to(outside,target_is_directory=True)
        self.assertNotEqual(self.call('download','https://example.invalid',self.root/'books/book.epub').returncode,0)
    def test_invalid_operation_does_not_call_helper(self):
        self.assertNotEqual(self.call('delete','https://example.invalid',self.root/'books/book.epub').returncode,0)
    def test_calibre_empty_search_is_not_a_missing_catalogue(self):
        self.stub('curl','''while [ "$#" -gt 0 ]; do
case "$1" in --output) shift; dest=$1;; esac
shift
done
printf '%s' "$TEST_HTTP_BODY" > "$dest"
echo "curl: (22) The requested URL returned error: 404" >&2
exit 22
''')
        route=self.root/'route';route.write_text('wlan0 00000000 0 0 0 0 0 00000000 0\n')
        env=dict(self.env,LIBRA2_OPDS_LAYOUT=str(REPO/'layout.conf'),LIBRA2_OPDS_CURL=str(self.root/'bin/curl'),LIBRA2_OPDS_ROUTE=str(route),TEST_HTTP_BODY='No books found')
        dest=self.root/'empty-feed'
        for path,body,success in [('/opds/search/nothing','No books found',True),('/opds','No books found',False),('/opds/search/nothing','Not found',False)]:
            env['TEST_HTTP_BODY']=body
            r=subprocess.run(['sh',REPO/'mainline/rootfs/usr/sbin/libra2-opds','fetch','http://example.invalid'+path,dest],env=env,text=True,capture_output=True)
            self.assertEqual(r.returncode==0,success,r.stderr)
            if success:self.assertIn('No matching books',dest.read_text())
            self.assertFalse(Path(str(dest)+'.part').exists())

    def test_http_error_uses_portable_head(self):
        self.stub('head','[ "$1" = -n ] || exit 99\nexec /usr/bin/head "$@"\n')
        self.stub('curl','echo "curl: (22) The requested URL returned error: 401" >&2\nexit 22\n')
        route=self.root/'route';route.write_text('wlan0 00000000 0 0 0 0 0 00000000 0\n')
        env=dict(self.env,LIBRA2_OPDS_LAYOUT=str(REPO/'layout.conf'),LIBRA2_OPDS_CURL=str(self.root/'bin/curl'),LIBRA2_OPDS_ROUTE=str(route),PATH=str(self.root/'bin')+os.pathsep+self.env['PATH'])
        r=subprocess.run(['sh',REPO/'mainline/rootfs/usr/sbin/libra2-opds','fetch','http://example.invalid',self.root/'feed'],env=env,text=True,capture_output=True)
        self.assertNotEqual(r.returncode,0);self.assertIn('asks for a login',r.stderr);self.assertIn('HTTP 401',r.stderr)
        self.assertFalse((self.root/'feed').exists())

if __name__=='__main__':unittest.main()
