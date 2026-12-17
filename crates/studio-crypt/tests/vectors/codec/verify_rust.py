"""Decodes this crate's encodings with the independent implementations of gen_vectors.py.

cargo test write_encodings_for_python -- --ignored  (with CODEC_XCHECK_OUT=<file>), then: python verify_rust.py <file>
"""
import gzip, io, json, lzma, struct, sys, zlib
import brotli, cramjam, lz4.block, lz4.frame, lzo, snappy, zstandard

plains = {n: bytes.fromhex(h) for n, h in (l.rstrip("\n").split("\t") for l in open("plains.tsv"))}

def strip(c, b, n):
    p = c.get("sizePrefix", "none")
    if p == "none":
        return b
    width, fmt = {"u32le": (4, "<I"), "u32be": (4, ">I"), "u64le": (8, "<Q")}[p]
    assert struct.unpack(fmt, b[:width])[0] == n
    return b[width:]

def dec(c, b, n):
    k = c["codec"]
    if k == "zlib": return zlib.decompress(b)
    if k == "deflate": return zlib.decompress(b, -15)
    if k == "gzip": return gzip.decompress(b)
    if k == "lz4Frame": return lz4.frame.decompress(b)
    if k == "lz4Block": return lz4.block.decompress(strip(c, b, n), uncompressed_size=n) if n else b""
    if k == "zstd": return zstandard.ZstdDecompressor().stream_reader(io.BytesIO(b)).read()
    if k == "lzma": return lzma.decompress(b, format=lzma.FORMAT_ALONE)
    if k == "xz": return lzma.decompress(b, format=lzma.FORMAT_XZ)
    if k == "lzma2Raw": return lzma.decompress(b, format=lzma.FORMAT_RAW, filters=[{"id": lzma.FILTER_LZMA2}])
    if k == "lzo1x": return lzo.decompress(strip(c, b, n), False, max(n, 1))[:n]
    if k == "snappy": return snappy.uncompress(b)
    if k == "snappyFramed": return bytes(cramjam.snappy.decompress(b))
    if k == "brotli": return brotli.decompress(b)
    raise ValueError(k)

ok = 0
for line in open(sys.argv[1]):
    cj, name, h = line.rstrip("\n").split("\t")
    c, p = json.loads(cj), plains[name]
    got = dec(c, bytes.fromhex(h), len(p))
    assert got == p, (cj, name)
    ok += 1
print(f"{ok} encodings decode with the independent implementations")
