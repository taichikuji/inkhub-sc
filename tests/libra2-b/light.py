"""Run the packaged ARM calibration helper against disposable NTX windows."""
import struct
import subprocess as sp


def check(path, data):
    helper = path/'light-table'
    helper.write_bytes(data)
    helper.chmod(0o700)
    fw = path/'lib/firmware'
    fw.mkdir(parents=True)
    hw = bytearray(1024)
    hw[:16] = b'HW CONFIG v3.0\0E'
    hw[16], hw[43], hw[58], hw[60] = 101, 10, 1, 1
    (fw/'b-hw').write_bytes(hw)
    rows = bytearray(844*3)
    for row, percent, a, b in [(0,20,0,149), (2,20,148,0), (0,50,0,194),
                               (2,50,194,0), (0,100,0,246), (2,100,246,0),
                               (1,50,168,169), (1,100,220,221)]:
        rows[row*844+35+percent] = a
        rows[row*844+235+percent] = b
    rows[135+20] = 255
    rows[844+33] = 7
    cat = bytearray(52)
    cat[:10] = b'{NTXFW-->\0'
    cat[46] = 2
    for kind, body in [(6, struct.pack('<IBB10x', 3, 5, 6)), (7, rows)]:
        cat.extend(struct.pack('<8sIHHI36x', bytes.fromhex('fffc5cc55cc5cfff'),
                               0x12345678, kind, 0, len(body)))
        cat.extend(body)
    slot = fw/'b-catalogue'
    slot.write_bytes(cat.ljust(256*512, b'\0'))
    cmd = ['qemu-arm', '-L', path, helper]
    table = sp.check_output(cmd)
    assert len(table) == 40400
    for p, w, expected in [(20, 0, (0,149,0,6)), (50,50,(168,169,5,7)),
                           (100,100,(246,0,5,6))]:
        assert struct.unpack_from('4B', table, 4*(100*w+p-1)) == expected
    for offset in (0, 52+56+4, 180+235+20):
        bad = bytearray(cat)
        bad[offset] = 0
        slot.write_bytes(bad.ljust(256*512, b'\0'))
        result = sp.run(cmd, stdout=sp.PIPE)
        assert result.returncode and not result.stdout
