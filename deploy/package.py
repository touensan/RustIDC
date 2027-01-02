"""Pack a freshly built RustIDC binary with its public and management directories."""
import argparse
import json
from pathlib import Path
from zipfile import ZipFile, ZipInfo, ZIP_DEFLATED

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('binary', type=Path)
parser.add_argument('public', type=Path, help='console/dist')
parser.add_argument('management', type=Path, help='console/dist-management')
parser.add_argument('output', type=Path)
parser.add_argument('--standard', action='store_true',
                    help='omit quick-install settings for manually managed projects')
args = parser.parse_args()
root = Path(__file__).resolve().parents[1]
binary, public, management = args.binary, args.public, args.management
if (any(p.is_symlink() for p in (binary, public, management)) or not binary.is_file()
        or not (public / 'console/index.html').is_file() or not (management / 'index.html').is_file()):
    parser.error('expected a regular binary and the built public and management directories')
manifest = (root / 'deploy/rustsite.json').read_bytes()
if args.standard:
    meta = json.loads(manifest)
    meta.pop('app')
    manifest = json.dumps(meta, indent=2).encode() + b'\n'
files = {'rustidc': binary, 'LICENSE': root / 'LICENSE', 'NOTICE.md': root / 'NOTICE.md'}
extensions = set('html htm js mjs css json webmanifest xml txt wasm ico webp avif svg png jpg jpeg '
                 'gif bmp mp3 mp4 ogg webm wav woff woff2 otf ttf eot pdf'.split())
for folder, source in (('public', public), ('management', management)):
    for path in sorted(source.rglob('*')):
        relative = path.relative_to(source)
        if path.is_symlink() or any(p.startswith('.') or '\\' in p or ':' in p for p in relative.parts):
            raise ValueError(relative)
        if path.is_dir():
            continue
        if (not path.is_file() or path.suffix[1:].lower() not in extensions
                or path.name.lower() in {'package.json', 'package-lock.json', 'credentials.json',
                                         'composer.json', 'rustsite.json'}):
            raise ValueError(relative)
        files[folder + '/' + relative.as_posix()] = path
with ZipFile(args.output, 'x') as archive:
    for name in ['rustsite.json', *files]:
        entry = ZipInfo(name)
        entry.create_system = 3
        entry.external_attr = (0o100755 if name == 'rustidc' else 0o100644) << 16
        data = manifest if name == 'rustsite.json' else files[name].read_bytes()
        archive.writestr(entry, data, compress_type=ZIP_DEFLATED)
with ZipFile(args.output) as archive:
    if archive.testzip() is not None or archive.namelist() != ['rustsite.json', *files]:
        raise ValueError('invalid ZIP')
