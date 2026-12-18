"""Check the distributed Windows runtime and archive without starting the GUI."""
from pathlib import Path
import gzip
import json
import hashlib
import tempfile
import subprocess
import os
from zipfile import ZipFile

root = Path.cwd()
build = root / '_mesonbuild/extreme-preview'
runtime = build / 'win-runtime'
installer = build / 'rnote-plus-extreme-win-installer.exe'
portable = build / 'rnote-plus-extreme-win-portable-x64.zip'
gui = runtime / 'bin/rnote-plus-extreme.exe'
cli = runtime / 'bin/rnote-plus-extreme-cli.exe'
inno = (build/'rnote_inno.iss').read_text(encoding='utf-8')
assert '#define app_id = "io.github.dysnyma.rnoteplus.extreme"' in inno
assert '#define MyAppExeName "rnote-plus-extreme.exe"' in inno
assert 'AppId={#app_id}' in inno and 'ArchitecturesAllowed=x64compatible' in inno
assert any(line.startswith('Name: "openwith";') and 'Flags: unchecked' in line
           for line in inno.splitlines())
assert installer.is_file() and portable.is_file()
with installer.open('rb') as binary:
    assert binary.read(2) == b'MZ'
for program in (gui, cli):
    assert hashlib.sha256(program.read_bytes()).digest() == hashlib.sha256((build/program.name).read_bytes()).digest()
assert b'_wputenv_s' in gui.read_bytes(), 'runtime did not pick up the installed font cache fix'
with ZipFile(portable) as archive:
    base = 'Rnote Plus Extreme Preview Portable'
    names = set(archive.namelist())
    for name in (f'{base}.exe', 'app/bin/rnote-plus-extreme.exe',
                 'app/bin/rnote-plus-extreme-cli.exe', 'app/share/glib-2.0/schemas/gschemas.compiled',
                 'app/etc/fonts/fonts.conf', 'app/share/icons/hicolor/scalable/apps/io.github.dysnyma.rnoteplus.extreme.svg'):
        assert f'{base}/{name}' in names, name
    assert all(not path.endswith(('/rnote.exe', '/rnote-plus.exe', '/rnote-plus-cli.exe')) for path in names)
    assert archive.testzip() is None
    for program in (gui, cli):
        assert hashlib.sha256(archive.read(f'{base}/app/bin/{program.name}')).digest() == hashlib.sha256(program.read_bytes()).digest()
    schemas = archive.read(f'{base}/app/share/glib-2.0/schemas/gschemas.compiled')
    assert b'io.github.dysnyma.rnoteplus.extreme' in schemas
    assert b'/io/github/dysnyma/rnoteplus/extreme/' in schemas
    fonts = archive.read(f'{base}/app/etc/fonts/fonts.conf')
    assert b'<cachedir prefix="xdg">rnote-plus-extreme/fontconfig</cachedir>' in fonts
    assert b'LOCAL_APPDATA_FONTCONFIG_CACHE' not in fonts

with tempfile.TemporaryDirectory(dir=build) as root_dir:
    env = dict(os.environ, PATH=os.environ['SystemRoot'] + '/System32', PANGOCAIRO_BACKEND='fc',
               XDG_CONFIG_HOME=root_dir, XDG_CACHE_HOME=root_dir, XDG_DATA_HOME=root_dir)
    version = subprocess.check_output([str(cli), '--version'], env=env, text=True).strip()
    print(version)
    fixtures = sorted((root / 'misc/file-tests').glob('*.rnote'))
    assert len(fixtures) == 6
    hashes = [hashlib.sha256(f.read_bytes()).digest() for f in fixtures]
    subprocess.run([str(cli), 'test', *map(str, fixtures)], env=env, check=True)
    assert hashes == [hashlib.sha256(f.read_bytes()).digest() for f in fixtures]
    # Exercise the distributed reader on a fresh synthetic copy.
    sample = json.loads(gzip.decompress((root/'misc/file-tests/v0-15-0-test.rnote').read_bytes()))
    sample['data']['engine_snapshot']['unsupported_extension'] = True
    unknown = Path(root_dir)/'unknown.rnote'
    unknown.write_bytes(gzip.compress(json.dumps(sample).encode()))
    original = unknown.read_bytes()
    result = subprocess.run([str(cli), 'test', str(unknown)], env=env, capture_output=True)
    assert result.returncode and b'unsupported_extension' in result.stdout + result.stderr
    assert unknown.read_bytes() == original
    print('Distributed CLI rejected unknown snapshot data and left the test copy intact')
for package in (installer, portable):
    with package.open('rb') as file:
        digest = hashlib.file_digest(file, 'sha256').hexdigest()
    print(f'{package.name}, {package.stat().st_size} bytes, SHA-256 {digest}')
