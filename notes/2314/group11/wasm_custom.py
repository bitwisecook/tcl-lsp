"""Print each custom section of a WASM module: name, then its payload with non-printables escaped."""
import sys

def leb(b, i):
    n = s = 0
    while True:
        x = b[i]; i += 1
        n |= (x & 0x7F) << s; s += 7
        if x < 0x80:
            return n, i

data = open(sys.argv[1], "rb").read()
i = 8
while i < len(data):
    sid = data[i]; size, j = leb(data, i + 1); end = j + size
    if sid == 0:
        nlen, k = leb(data, j)
        name = data[k:k + nlen].decode()
        payload = data[k + nlen:end]
        print(name, payload.decode("latin-1").encode("unicode_escape").decode())
    i = end
