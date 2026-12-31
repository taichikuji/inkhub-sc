"""Private, offline audit of the E70K10B head. Never print raw DT properties."""
import gzip
import hashlib
import struct
import sys
from pathlib import Path

from stock import check, require

DT_START = 1286 * 512
DT_SIZE = 250 * 512


def u32(data, pos=0):
    return struct.unpack_from('>I', data, pos)[0]


def tree(blob):
    # FDT v17. Keep only the structure and properties in memory.
    magic, size, pos, names, _, version, _, _, ns, length = struct.unpack_from('>10I', blob)
    end = pos + length
    require(magic == 0xd00dfeed and version == 17 and
            40 <= pos < end <= names <= names+ns <= size <= len(blob), 'invalid stock FDT')
    nodes, stack = {}, []
    while pos < end:
        token = u32(blob, pos)
        pos += 4
        if token == 1:
            stop = blob.index(b'\0', pos, end)
            name = blob[pos:stop].decode('ascii')
            require('/' not in name and (bool(name) == bool(stack)), 'bad node')
            stack.append(name)
            path = '/'.join(stack)
            require(path not in nodes, 'duplicate node')
            nodes[path] = {}
            pos = (stop + 4) & ~3
        elif token == 2 and stack:
            stack.pop()
        elif token == 3 and stack:
            n, offset = struct.unpack_from('>II', blob, pos)
            pos += 8
            require(offset < ns and pos+n <= end, 'invalid property bounds')
            stop = blob.index(b'\0', names+offset, names+ns)
            key = blob[names+offset:stop].decode('ascii')
            props = nodes['/'.join(stack)]
            require(key not in props, 'duplicate property')
            props[key] = blob[pos:pos+n]
            pos = (pos+n+3) & ~3
        elif token == 9 and not stack and '' in nodes:
            return nodes
        elif token != 4:
            raise ValueError('bad FDT token')
    raise ValueError('missing FDT end')


def compatible(props, name):
    return name in props.get('compatible', b'').split(b'\0')


def vcom_readback(selector, vddh_ext):
    # Kobo sy7636.h SY7636_SET_VCOM_MV and VDDH_EXT_WID versus the
    # pinned sy7636a_get_vcom_voltage_op. This models bytes in RAM only.
    require(0 <= selector <= 0x1ff and 0 <= vddh_ext <= 31, 'invalid selector')
    low = selector & 0xff
    high = ((selector >> 8) << 7) | vddh_ext
    return low | ((high >> 7) << 8), (low | (high << 8)) & 0x1ff


def wiring(nodes, selector=None):
    require(compatible(nodes[''], b'fsl,imx6sll'), 'unexpected SoC')
    refs = {}
    for props in nodes.values():
        for key in ('phandle', 'linux,phandle'):
            if key in props:
                handle = props[key]
                require(len(handle) == 4 and u32(handle) not in (0, 0xffffffff)
                        and refs.setdefault(handle, props) is props, 'ambiguous phandle')

    def device(bus, address, name):
        matches = []
        for path, props in nodes.items():
            parent = nodes.get(path.rpartition('/')[0], {})
            if compatible(props, name) and props.get('reg') == struct.pack('>I', address) \
                    and parent.get('reg', b'')[:4] == struct.pack('>I', bus):
                require(all(n.get('status', b'okay\0') in (b'okay\0', b'ok\0')
                            for n in (parent, props)), 'disabled stock device')
                matches.append(props)
        require(len(matches) == 1, 'missing or ambiguous '+name.decode())
        return matches[0]

    def gpio(props, field, bank, pin, flags):
        data = props.get(field, b'')
        controller = refs.get(data[:4], {})
        base = 0x209c000 + (bank-1)*0x4000
        require('gpio-controller' in controller and
                controller.get('reg', b'')[:4] == struct.pack('>I', base) and
                data[4:] == struct.pack('>II', pin, flags), 'unconfirmed '+field)

    elan = device(0x21a4000, 0x10, b'elan,ekth3500')
    gpio(elan, 'gpio_intr', 4, 24, 0)
    gpio(elan, 'gpio_elan_rst', 4, 18, 0)
    print('Elan EKTH3500: GPIO4_24 IRQ and GPIO4_18 reset confirmed')
    lm = device(0x21a0000, 0x36, b'ti,lm3630a_bl')
    gpio(lm, 'gpios', 2, 10, 0)
    gpio(lm, 'pwron', 5, 13, 0)
    print('LM3630A: HWEN and power pins match')
    sy = device(0x21a4000, 0x62, b'Silergy,sy7636')
    for field, pin in [('pwrgood', 13), ('vcom_ctrl', 3), ('powerup', 8), ('pwrall', 14)]:
        gpio(sy, 'gpio_pmic_'+field, 2, pin, 0)
    # Compare against the published B00 DTS without using it to program hardware.
    fields = dict(on_delay1=2, on_delay2=2, on_delay3=2, on_delay4=2,
                  VLDO=3, VPDD=2, vddh_ext=0, vpdd_len=5, vp_ext=1, vee_ext=1)
    different = [k for k, v in fields.items() if sy.get(k) != struct.pack('>I', v)]
    print('SY7636: pins match. B00 differences or missing fields:', ', '.join(different) or 'none')
    if selector is not None and len(sy.get('vddh_ext', b'')) == 4:
        vendor, pinned = vcom_readback(selector, u32(sy['vddh_ext']))
        print('VCOM decoder comparison for this DT only:',
              'coincident' if vendor == pinned else 'MISMATCH')
    pmic = device(0x21a8000, 0x32, b'ricoh,ricoh619')
    gpio(pmic, 'gpios', 4, 19, 1)
    gpio(pmic, 'gpio_chg', 4, 20, 1)
    gpio(pmic, 'gpio_bat_low', 3, 28, 1)
    cpu = next((p for p in nodes.values() if p.get('device_type') == b'cpu\0'), {})
    for supply, rail in [('arm-supply', 5), ('soc-supply', 2)]:
        target = refs.get(cpu.get(supply), {})
        name = target.get('regulator-name', b'').rstrip(b'\0').upper()
        same = name in (f'DC{rail}'.encode(), f'DCDC{rail}'.encode())
        expected = {5: (712500, 1100000), 2: (662500, 1000000)}
        limits = tuple(target.get('regulator-'+k+'-microvolt') for k in ('min', 'max'))
        print('Stock constraints', supply, 'match' if limits == tuple(
            struct.pack('>I', v) for v in expected[rail]) else 'unconfirmed')
        print('Ricoh', supply, f'DC{rail}', 'match' if same else 'unconfirmed')


def inspect(folder, manifest):
    require('head' in manifest['parts'], 'system archive required')
    with gzip.open(folder/'head.gz') as f:
        f.seek(1024*512)
        hw = f.read(1024)
        f.seek(DT_START)
        slot = f.read(DT_SIZE)
        f.seek(14336*512-16)
        record = f.read(16)
        header = f.read(48)
    require(record[:8] == bytes.fromhex('fff5afff78563412') and any(header) and
            50+header[38] < int.from_bytes(record[8:12], 'little') <= 20480*512,
            'invalid waveform record')
    vcom = -int.from_bytes(hw[55:57], 'big', signed=True)
    require(50 <= vcom <= 305, 'VCOM fails upstream guard')
    print('Waveform header and per-unit VCOM in range. Selector bit 8:',
          'set' if vcom & 256 else 'clear')
    wiring(tree(slot), vcom)
    return hashlib.sha256(slot).hexdigest()


if __name__ == '__main__':
    folder = Path(sys.argv[1])
    manifest = check(folder)
    digest = inspect(folder, manifest)
    if len(sys.argv) == 4:
        second, work = map(Path, sys.argv[2:])
        require(not folder.samefile(second) and manifest == check(second),
                'two matching verified archives required')
        for part in manifest['parts']:
            name = part+'.gz'
            require(not (folder/name).samefile(second/name), 'shared backup file')
        (work/'unit').write_text(manifest['unit'])
        (work/'stock-dtb').write_text(digest)
