"""Pack a freshly built RustIDC binary and its matching public directory."""
import sys
from pathlib import Path
from zipfile import ZipFile, ZipInfo, ZIP_DEFLATED

root = Path(__file__).resolve().parents[1]
binary, public, output = map(Path, sys.argv[1:])
assert binary.is_file() and (public / 'console/index.html').is_file()
files = {'rustidc': binary, 'rustsite.json': root / 'deploy/rustsite.json',
         'LICENSE': root / 'LICENSE', 'NOTICE.md': root / 'NOTICE.md'}
for path in sorted(public.rglob('*')):
    relative = path.relative_to(public)
    if path.is_symlink() or any(p.startswith('.') for p in relative.parts):
        raise ValueError(relative)
    if path.is_file():
        files['public/' + relative.as_posix()] = path
with ZipFile(output, 'x') as archive:
    for name, path in files.items():
        entry = ZipInfo(name)
        entry.external_attr = (0o100755 if name == 'rustidc' else 0o100644) << 16
        archive.writestr(entry, path.read_bytes(), compress_type=ZIP_DEFLATED)
with ZipFile(output) as archive:
    assert archive.testzip() is None and archive.namelist() == list(files)
