"""Vendor a pinned local Git tree. Refuse drift including extra files."""
import hashlib, json, subprocess, sys
from pathlib import Path

dest = Path(__file__).resolve().parents[1] / 'rust-core' / 'vendor' / 'smapimath-core'
manifest = dest.parent / 'sampimath.json'
def git(*args):
    return subprocess.check_output(['git', '-C', sys.argv[1], *args])

def hashes(files):
    return {name: hashlib.sha256(data).hexdigest() for name, data in files.items()}

old = json.loads(manifest.read_text()) if manifest.exists() else {}
current = {p.relative_to(dest).as_posix():p.read_bytes() for p in dest.rglob('*') if p.is_file()}
if hashes(current) != old.get('files', {}):
    sys.exit('Snapshot has local changes')
sha = git('rev-parse', '--verify', (sys.argv[2] if len(sys.argv)>2 else old['commit'])+'^{commit}').decode().strip()
prefix = 'crates/smapimath-core/'
files = {}
for path in git('ls-tree','-r','--name-only',sha,'--',prefix,'THIRD_PARTY.md').decode().splitlines():
    files[path.removeprefix(prefix)] = git('show',sha+':'+path)
assert 'src/board.rs' in files and 'Cargo.toml' in files
dest.mkdir(parents=True, exist_ok=True)
for name, data in files.items():
    (dest/name).parent.mkdir(parents=True, exist_ok=True)
    (dest/name).write_bytes(data)
for name in current.keys()-files.keys():
    (dest/name).unlink()
manifest.write_text(json.dumps(dict(commit=sha,files=hashes(files)),indent=2,sort_keys=True)+'\n')
