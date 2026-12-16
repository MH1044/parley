"""Writes app/src-tauri/icons/icon.icns, the macOS app icon, from icon-1024.png.

Usage: python scripts/make-icns.py
An .icns file is the tag "icns", the file length, and one chunk per size (a four-letter type, the
chunk length, a PNG). Needs Pillow. Run scripts/make-icon.py first when the artwork changes.
"""
import io
import os
import struct
from PIL import Image

HERE = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'app', 'src-tauri', 'icons')
# (chunk type, pixel size): PNG-compressed sizes from 16 px to 1024 px.
SIZES = [('icp4', 16), ('icp5', 32), ('icp6', 64), ('ic07', 128), ('ic08', 256), ('ic09', 512), ('ic10', 1024)]

source = Image.open(os.path.join(HERE, 'icon-1024.png')).convert('RGBA')
chunks = b''
for kind, size in SIZES:
    buffer = io.BytesIO()
    source.resize((size, size), Image.LANCZOS).save(buffer, 'PNG')
    data = buffer.getvalue()
    chunks += kind.encode('ascii') + struct.pack('>I', len(data) + 8) + data
out = b'icns' + struct.pack('>I', len(chunks) + 8) + chunks
with open(os.path.join(HERE, 'icon.icns'), 'wb') as f:
    f.write(out)
print('wrote icon.icns,', len(out), 'bytes')
