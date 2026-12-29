"""Exercise the pinned dufs server with only disposable fixtures.
Usage: python3 tests/web/share-server.py /path/to/dufs [qemu-arm-static]
"""
import base64,json,pathlib,socket,subprocess,sys,tempfile,time,urllib.request,urllib.error,re
repo=pathlib.Path(__file__).resolve().parents[2]
assets=repo/'mainline/rootfs/usr/share/inkhub/share'
with tempfile.TemporaryDirectory(prefix='inkhub-share-') as tmp:
    root=pathlib.Path(tmp);(root/'Existing.epub').write_bytes(b'existing book');(root/'Existing.sdr').mkdir();(root/'._Existing.epub').write_bytes(b'metadata')
    sock=socket.socket();sock.bind(('127.0.0.1',0));port=sock.getsockname()[1];sock.close()
    command=sys.argv[2:]+[sys.argv[1],'--bind','127.0.0.1','--port',str(port),'--assets',str(assets),'--hidden','.inkhub-upload-*,*.sdr,._*,.DS_Store','--allow-upload','--allow-delete',str(root)]
    process=subprocess.Popen(command,stdout=subprocess.DEVNULL,stderr=subprocess.PIPE)
    origin=f'http://127.0.0.1:{port}'
    def request(path='/',method='GET',data=None,headers=None):
        try:
            with urllib.request.urlopen(urllib.request.Request(origin+path,data=data,headers=headers or {},method=method),timeout=5) as response:return response.status,response.read(),response.headers
        except urllib.error.HTTPError as e:return e.code,e.read(),e.headers
    try:
        for _ in range(60):
            try:status,html,_=request();break
            except OSError:time.sleep(.1)
        else:raise AssertionError('dufs did not start: '+process.stderr.read().decode())
        assert status==200 and b'InkHub' in html and b'Choose files' in html
        data=json.loads(base64.b64decode(re.search(rb'<template id="index-data">([^<]+)',html)[1]))
        assert [p['name'] for p in data['paths']]==['Existing.epub'],data
        css=re.search(rb'href="([^"]*index.css[^"]*)"',html)[1].decode()
        assert b'--paper:' in request(css)[1]
        js=re.search(rb'src="([^"]*index.js[^"]*)"',html)[1].decode()
        assert b'Overwrite' in request(js)[1]
        assert request('/.inkhub-upload-probe','PUT',b'new book')[0]==201
        # Incomplete uploads are kept off the listing, then atomically renamed.
        # dufs 0.46 does not implement conditional MOVE. The browser checks HEAD
        # immediately before finalising; share-ui.cjs verifies collisions stop there.
        assert request('/Existing.epub','HEAD')[0]==200
        assert request('/New%20book.epub','HEAD')[0]==404
        assert request('/.inkhub-upload-probe','MOVE',headers={'Destination':origin+'/New%20book.epub','Overwrite':'F'})[0] in (201,204)
        assert request('/New%20book.epub')[1]==b'new book'
        assert request('/New%20folder/','MKCOL')[0]==201
        assert request('/','PROPFIND',headers={'Depth':'1'})[0]==207
        assert request('/New%20book.epub','DELETE')[0]==204
        print('Wi-Fi Share server: custom assets, hidden metadata, atomic uploads, staged MOVE, folders, download, WebDAV and delete passed.')
    finally:
        process.terminate()
        try:process.wait(timeout=3)
        except subprocess.TimeoutExpired:process.kill();process.wait()
