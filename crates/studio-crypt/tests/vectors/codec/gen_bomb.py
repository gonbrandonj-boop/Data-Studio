"""brotli_bomb_10g.br: 10 GiB of zero bytes through brotli 1.2.1 (C, pip `brotli`) at quality 5, about 16 KB."""
import brotli
c = brotli.Compressor(quality=5)
chunk = bytes(64 << 20)
out = bytearray()
for _ in range(160):
    out += c.process(chunk)
out += c.finish()
open("brotli_bomb_10g.br", "wb").write(out)
print(len(out))
