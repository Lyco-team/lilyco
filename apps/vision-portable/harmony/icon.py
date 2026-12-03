"""Write the required launcher icon as a PNG without image tool dependencies."""

from pathlib import Path
import struct
import sys
import zlib


def chunk(kind: bytes, value: bytes) -> bytes:
    return struct.pack(">I", len(value)) + kind + value + struct.pack(">I", zlib.crc32(kind + value))


size = 96
pixels = bytearray()
for y in range(size):
    pixels.append(0)
    for x in range(size):
        top_left = (22 <= x < 29 and 22 <= y < 57) or (22 <= x < 58 and 22 <= y < 29)
        bottom_right = (67 <= x < 74 and 39 <= y < 74) or (38 <= x < 74 and 67 <= y < 74)
        pixels.extend((139, 241, 201) if top_left or bottom_right else (25, 35, 46))

path = Path(sys.argv[1])
path.parent.mkdir(parents=True, exist_ok=True)
path.write_bytes(
    b"\x89PNG\r\n\x1a\n"
    + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 2, 0, 0, 0))
    + chunk(b"IDAT", zlib.compress(pixels))
    + chunk(b"IEND", b"")
)
