"""Books stay writable; Notes are downloadable; other card files stay private.
Runs the pinned dufs binary against disposable fixtures only.
"""
import base64,json,pathlib,socket,subprocess,sys,tempfile,time,urllib.request,urllib.error,re
repo=pathlib.Path(__file__).resolve().parents[2]
assets=repo/'mainline/rootfs/usr/share/inkhub/share'
with tempfile.TemporaryDirectory(prefix='inkhub-share-notes-') as tmp:
    root=pathlib.Path(tmp); (root/'Books').mkdir(); (root/'Notes').mkdir()
    (root/'Books/Book.epub').write_bytes(b'book'); (root/'Notes/Export.md').write_bytes(b'notes')
    private=root.parent/(root.name+'-private'); private.write_bytes(b'private settings')
    (root/'Books/outside').symlink_to(private)
    sock=socket.socket();sock.bind(('127.0.0.1',0));port=sock.getsockname()[1];sock.close()
    command=sys.argv[2:]+[sys.argv[1],'--bind','127.0.0.1','--port',str(port),'--assets',str(assets),
        '--auth','@/Books:rw,/Notes','--hidden','.annotation-export-*,.annotation-export.lock',
        '--allow-upload','--allow-delete',str(root)]
    process=subprocess.Popen(command,stdout=subprocess.DEVNULL,stderr=subprocess.PIPE)
    origin=f'http://127.0.0.1:{port}'
    def request(path='/',method='GET',data=None,headers=None):
        try:
            with urllib.request.urlopen(urllib.request.Request(origin+path,data=data,headers=headers or {},method=method),timeout=5) as response:return response.status,response.read()
        except urllib.error.HTTPError as e:return e.code,e.read()
    def listing(path):
        status,html=request(path);assert status==200,(path,status,html[:100])
        data=json.loads(base64.b64decode(re.search(rb'<template id="index-data">([^<]+)',html)[1]))
        return data
    try:
        for _ in range(60):
            try:status,_=request();break
            except OSError:time.sleep(.1)
        else:raise AssertionError('server did not start: '+process.stderr.read().decode())
        assert {p['name'] for p in listing('/')['paths']}=={'Books','Notes'}
        assert request('/Books/Book.epub')==(200,b'book')
        assert request('/Notes/Export.md')==(200,b'notes')
        assert listing('/Notes/')['allow_upload'] is False
        assert request('/Books/New.epub','PUT',b'new')[0]==201
        assert request('/Books/New.epub','DELETE')[0]==204
        for path in ['/Private.txt','/libra2-linux/settings.conf','/Books/outside','/Books/%2e%2e/Private.txt','/Books/%2e%2e/libra2-linux/settings.conf']:
            assert request(path)[0] in (400,401,403,404),(path,request(path))
        for path in ['/','/New.txt','/libra2-linux/settings.conf','/Notes/Export.md']:
            assert request(path,'PUT',b'not allowed')[0] in (401,403),path
        assert request('/Notes/Export.md','DELETE')[0] in (401,403)
        assert request('/Books/Book.epub','MOVE',headers={'Destination':origin+'/libra2-linux/settings.conf'})[0] in (401,403)
        assert request('/','PROPFIND',headers={'Depth':'1'})[0]==207
        assert request('/libra2-linux/settings.conf','PROPFIND',headers={'Depth':'0'})[0] in (401,403)
        print('Wi-Fi Share: Books writable, Notes read-only, private paths, traversal, symlinks and cross-folder MOVE blocked.')
    finally:
        private.unlink(missing_ok=True)
        process.terminate()
        try:process.wait(timeout=3)
        except subprocess.TimeoutExpired:process.kill();process.wait()
