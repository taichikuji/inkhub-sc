#!/usr/bin/env python3
"""Check private helper boundaries without accessing the network."""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

REPO=Path(__file__).resolve().parent.parent

class PrivateWeather(unittest.TestCase):
    def setUp(self):
        self.tmp=tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root=Path(self.tmp.name)
        (self.root/'bin').mkdir()
        self.env=dict(os.environ,INKHUB_REMARKABLE_ROOT=str(self.root))
        for key in list(self.env):
            if key.startswith('LIBRA2_WEATHER_'): del self.env[key]
    def stub(self,name,text):
        path=self.root/'bin'/name
        path.write_text('#!/bin/sh\nset -eu\n'+text)
        path.chmod(0o700)
    def test_private_paths_and_no_lifecycle_signal(self):
        self.stub('libra2-weather','printf "%s\\n" "$LIBRA2_WEATHER_HOME" "$LIBRA2_WEATHER_STATE" "$LIBRA2_WEATHER_LAYOUT" "$LIBRA2_WEATHER_CURL" "$POWER_LAUNCHER_PROCESS" "$@"\n')
        result=subprocess.check_output([REPO/'tools/remarkable-weather.sh','geocode','Test town'],env=self.env,text=True).splitlines()
        self.assertEqual(result,[str(self.root/'preferences/home.conf'),str(self.root/'cache/weather/manual'),str(self.root/'weather.conf'),str(self.root/'bin/remarkable-weather-curl'),'inkhub-weather-no-signal','geocode','Test town'])
    def test_selected_cache_is_preserved(self):
        self.stub('libra2-weather','printf "%s" "$LIBRA2_WEATHER_STATE"\n')
        cache=str(self.root/'cache/weather/51.5_-0.12')
        result=subprocess.check_output([REPO/'tools/remarkable-weather.sh','fetch'],env=dict(self.env,LIBRA2_WEATHER_STATE=cache),text=True)
        self.assertEqual(result,cache)
    def test_fixture_import_does_not_require_head_byte_option(self):
        (self.root/'bin/libra2-weather').symlink_to(REPO/'br2-external/board/kobo/libra2/rootfs-overlay/usr/sbin/libra2-weather')
        self.stub('head','exit 99\n')
        fixture=REPO/'mainline/src/libra2-launcher2/libra2-ui/fixtures/open-meteo-geocoding.json'
        subprocess.run([REPO/'tools/remarkable-weather.sh','geocode','Test town','--fixture',fixture],
            env=dict(self.env,PATH=str(self.root/'bin')+os.pathsep+self.env['PATH']),
            check=True,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
        self.assertEqual((self.root/'cache/weather/manual/geocode.json').read_bytes(),fixture.read_bytes())
    def test_https_limits_and_query_are_separate_arguments(self):
        self.stub('curl','printf "%s\\n" "$@"\n')
        query='name=A town & village; $(false)'
        result=subprocess.check_output([REPO/'tools/remarkable-weather-curl.sh','--get','https://example.invalid','--data-urlencode',query],env=self.env,text=True).splitlines()
        self.assertEqual(result,['--proto','=https','--proto-redir','=https','--max-redirs','5','--max-filesize','1048576','--get','https://example.invalid','--data-urlencode',query])

if __name__=='__main__': unittest.main()
