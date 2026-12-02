"""Generate the Slint launcher assets from the shared original Yasomi geometry."""
from pathlib import Path
import struct
from branding import png

root = Path(__file__).resolve().parents[1]
images = [png(size) for size in (16, 24, 32, 48, 64, 128, 256)]
(root / 'assets/logo.png').write_bytes(images[-1])
offset = 6 + 16 * len(images)
entries = []
for size, image in zip((16, 24, 32, 48, 64, 128, 256), images):
    entries.append(struct.pack('<BBBBHHII', size % 256, size % 256, 0, 0, 1, 32, len(image), offset))
    offset += len(image)
(root / 'assets/yasomi.ico').write_bytes(struct.pack('<HHH', 0, 1, len(images)) + b''.join(entries) + b''.join(images))
