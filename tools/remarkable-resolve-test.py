#!/usr/bin/env python3
"""Check the private adapter against stock resolvectl output shapes."""
import os, pathlib, subprocess, tempfile, unittest
REPO=pathlib.Path(__file__).resolve().parents[1]
class Resolve(unittest.TestCase):
 def setUp(self):
  self.temp=tempfile.TemporaryDirectory();self.root=pathlib.Path(self.temp.name)
  self.tool=self.root/'resolvectl';self.args=self.root/'args'
  self.env=dict(os.environ,INKHUB_RESOLVECTL=str(self.tool),RESOLVE_TEST_ARGS=str(self.args))
 def tearDown(self):self.temp.cleanup()
 def stub(self,reply,status=0):
  self.tool.write_text('#!/bin/sh\nprintf "%s\\n" "$@" > "$RESOLVE_TEST_ARGS"\ncat <<\'REPLY\'\n'+reply+'\nREPLY\nexit '+str(status)+'\n');self.tool.chmod(0o755)
 def run_query(self,name='max.local'):
  return subprocess.run([REPO/'tools/remarkable-resolve.sh',name],env=self.env,capture_output=True,text=True)
 def test_stock_output_and_protocol(self):
  self.stub('max.local: 192.168.4.4             -- link: wlan0')
  r=self.run_query('MAX.local');self.assertEqual(r.returncode,0);self.assertEqual(r.stdout,'192.168.4.4\n')
  self.assertEqual(self.args.read_text().splitlines(),['-4','--legend=no','--protocol=mdns','query','max.local'])
 def test_first_ipv4_only(self):
  self.stub('max.local: 192.168.4.4 -- link: wlan0\n           10.11.99.2 -- link: usb0')
  self.assertEqual(self.run_query().stdout,'192.168.4.4\n')
 def test_invalid_answers_fail(self):
  for reply in ['','max.local: 999.2.3.4','max.local: 1.2.3','max.local: ::1','max.local: 1.2.x.4']:
   self.stub(reply);self.assertNotEqual(self.run_query().returncode,0)
 def test_failed_query_is_not_an_address(self):
  self.stub('max.local: 192.168.4.4',1);r=self.run_query();self.assertNotEqual(r.returncode,0);self.assertEqual(r.stdout,'')
 def test_invalid_names_never_reach_resolver(self):
  self.stub('max.local: 192.168.4.4')
  for name in ['','--help','x.com','a.local;whoami','a b.local','a'*254+'.local']:
   self.assertNotEqual(self.run_query(name).returncode,0);self.assertFalse(self.args.exists())
 def test_missing_resolver_explains_fallback(self):
  r=self.run_query();self.assertNotEqual(r.returncode,0);self.assertIn('IP address',r.stderr)
if __name__=='__main__':unittest.main()
