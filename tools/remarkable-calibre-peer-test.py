#!/usr/bin/env python3
"""Disposable Calibre-protocol peer. Run on the same Wi-Fi as the test device."""
import argparse, json, socket, struct, time
from pathlib import Path
p=argparse.ArgumentParser();p.add_argument('--device',required=True);p.add_argument('--book',type=Path,required=True);p.add_argument('--mode',choices=['complete','reset','cancel'],required=True);a=p.parse_args()
book=a.book.read_bytes()
with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as udp, socket.socket() as tcp:
    udp.bind(('',54982));udp.settimeout(60)
    tcp.bind(('',0));tcp.listen(1);tcp.settimeout(60)
    port=tcp.getsockname()[1]
    print('READY',flush=True)
    while True:
        data,addr=udp.recvfrom(256)
        if addr[0]==a.device and data==b'hello':
            udp.sendto(f'calibre wireless device client (on InkHub test);,{port}'.encode(),addr);break
    conn,addr=tcp.accept()
    assert addr[0]==a.device
    with conn:
        conn.settimeout(30)
        def send(op,arg):
            data=json.dumps([op,arg],separators=(',',':')).encode();conn.sendall(str(len(data)).encode()+data)
        def receive():
            prefix=b''
            while True:
                c=conn.recv(1)
                if not c:raise RuntimeError('connection closed')
                if c==b'[':break
                prefix+=c
                assert len(prefix)<12
            left=int(prefix)-1;data=b'['
            while left:
                chunk=conn.recv(left)
                if not chunk:raise RuntimeError('short reply')
                data+=chunk;left-=len(chunk)
            return json.loads(data)
        send(9,{});assert receive()[0]==0
        name='InkHub Calibre Transfer Check.epub' if a.mode=='complete' else 'InkHub Calibre Interrupted Check.epub'
        send(8,{'lpath':name,'length':len(book) if a.mode=='complete' else len(book)+1000000,'thisBook':0,'totalBooks':1})
        assert receive()[0]==0
        if a.mode=='complete':
            conn.sendall(book);send(12,{});assert receive()[0]==0
            print('TRANSFER COMPLETE',flush=True)
        elif a.mode=='reset':
            conn.sendall(book[:128]);time.sleep(.5)
            conn.setsockopt(socket.SOL_SOCKET,socket.SO_LINGER,struct.pack('ii',1,0))
            print('RESET SENT',flush=True)
        else:
            conn.sendall(book[:128]);print('PARTIAL SENT; stop Calibre on the device',flush=True)
            assert conn.recv(1)==b''
            print('CANCELLED',flush=True)
