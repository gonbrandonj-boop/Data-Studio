"""Cross-check vectors for src/codec: streams written by independent implementations, decoded by the Rust tests.

Python 3.14 standard library (zlib, gzip, lzma = C zlib and liblzma) and pip packages: lz4 4.4.5 (C lz4),
zstandard 0.26.0 (C zstd), brotli 1.2.1 (C brotli), python-snappy 0.7.3 and cramjam 2.15.0 (snappy raw / framed),
python-lzo 1.16 (C LZO 2.x, lzo1x_1 and lzo1x_999). Run: python gen_vectors.py (writes plains.tsv and python_xcheck.tsv here)
"""
import gzip, json, lzma, random, struct, zlib
import brotli, cramjam, lz4.block, lz4.frame, lzo, snappy, zstandard

rng = random.Random(1)
words = b"alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu".split()
text = b" ".join(rng.choice(words) for _ in range(4000))
plains = {
    "empty": b"",
    "a": b"a",
    "hello": b"hello, world\n",
    "text": text,
    "random": random.Random(2).randbytes(3000),
}

def raw_deflate(p, level):
    c = zlib.compressobj(level, zlib.DEFLATED, -15)
    return c.compress(p) + c.flush()

def zstd_stream(p):  # no content size in the frame header
    return zstandard.ZstdCompressor(level=19, write_content_size=False).compress(p)

L2 = [{"id": lzma.FILTER_LZMA2, "preset": 6}]
cases = [
    ({"codec": "zlib"}, "python zlib level 6", lambda p: zlib.compress(p, 6)),
    ({"codec": "zlib"}, "python zlib level 9", lambda p: zlib.compress(p, 9)),
    ({"codec": "deflate"}, "python zlib wbits -15 level 9", lambda p: raw_deflate(p, 9)),
    ({"codec": "gzip"}, "python gzip mtime 0", lambda p: gzip.compress(p, mtime=0)),
    ({"codec": "lz4Frame"}, "lz4.frame default", lambda p: lz4.frame.compress(p)),
    ({"codec": "lz4Frame"}, "lz4.frame content size, checksum, independent blocks",
     lambda p: lz4.frame.compress(p, store_size=True, content_checksum=True, block_linked=False)),
    ({"codec": "lz4Block", "sizePrefix": "none"}, "lz4.block store_size False", lambda p: lz4.block.compress(p, store_size=False)),
    ({"codec": "lz4Block", "sizePrefix": "u32le"}, "lz4.block store_size True", lambda p: lz4.block.compress(p, store_size=True)),
    ({"codec": "zstd"}, "zstandard level 3", lambda p: zstandard.ZstdCompressor(level=3).compress(p)),
    ({"codec": "zstd"}, "zstandard level 19 no content size", zstd_stream),
    ({"codec": "lzma"}, "python lzma FORMAT_ALONE", lambda p: lzma.compress(p, format=lzma.FORMAT_ALONE)),
    ({"codec": "xz"}, "python lzma FORMAT_XZ", lambda p: lzma.compress(p, format=lzma.FORMAT_XZ)),
    ({"codec": "xz"}, "python lzma FORMAT_XZ check sha256",
     lambda p: lzma.compress(p, format=lzma.FORMAT_XZ, check=lzma.CHECK_SHA256)),
    ({"codec": "lzma2Raw"}, "python lzma FORMAT_RAW lzma2 preset 6", lambda p: lzma.compress(p, format=lzma.FORMAT_RAW, filters=L2)),
    ({"codec": "lzo1x", "sizePrefix": "none"}, "python-lzo level 1 no header", lambda p: lzo.compress(p, 1, False)),
    ({"codec": "lzo1x", "sizePrefix": "none"}, "python-lzo level 9 (lzo1x_999) no header", lambda p: lzo.compress(p, 9, False)),
    ({"codec": "lzo1x", "sizePrefix": "u32be"}, "python-lzo level 1, header byte f0 dropped",
     lambda p: lzo.compress(p, 1, True)[1:]),
    ({"codec": "snappy"}, "python-snappy compress", lambda p: snappy.compress(p)),
    ({"codec": "snappyFramed"}, "cramjam.snappy.compress (framed)", lambda p: bytes(cramjam.snappy.compress(p))),
    ({"codec": "brotli"}, "brotli quality 11", lambda p: brotli.compress(p)),
    ({"codec": "brotli"}, "brotli quality 1 lgwin 10", lambda p: brotli.compress(p, quality=1, lgwin=10)),
]
with open("plains.tsv", "w", newline="\n") as f:
    for name, p in plains.items():
        f.write(f"{name}\t{p.hex()}\n")
with open("python_xcheck.tsv", "w", newline="\n") as f:
    for codec, source, fn in cases:
        for name, p in plains.items():
            f.write("\t".join([json.dumps(codec, separators=(",", ":")), name, fn(p).hex(), source]) + "\n")
