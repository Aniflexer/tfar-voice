
import sys, os, struct
def read_cstr(f):
    b = bytearray()
    while True:
        c = f.read(1)
        if not c or c == b'\0': return b.decode('utf-8', 'replace')
        b += c
def read_pbo(path):
    f = open(path, 'rb')
    entries = []; props = {}
    while True:
        name = read_cstr(f)
        mime, orig, res, ts, size = struct.unpack('<5I', f.read(20))
        if name == '' and mime == 0x56657273:
            while True:
                k = read_cstr(f)
                if k == '': break
                props[k] = read_cstr(f)
            continue
        if name == '': break
        entries.append((name, mime, orig, size))
    data_start = f.tell()
    return f, entries, props, data_start
def extract(path, out):
    f, entries, props, off = read_pbo(path)
    os.makedirs(out, exist_ok=True)
    with open(os.path.join(out, '$PROPS$.txt'), 'w') as p:
        for k, v in props.items(): p.write(f'{k}={v}\n')
    for name, mime, orig, size in entries:
        f.seek(off); data = f.read(size); off += size
        if mime == 0x43707273: data = b'[compressed]'
        dst = os.path.join(out, name.replace('\\', os.sep))
        os.makedirs(os.path.dirname(dst) or out, exist_ok=True)
        open(dst, 'wb').write(data)
    print(len(entries), 'files', props)
if __name__ == '__main__':
    extract(sys.argv[1], sys.argv[2])
