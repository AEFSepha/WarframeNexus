"""Collect dependency license texts from the locked Windows Cargo graph."""
from pathlib import Path
import json, shutil
ROOT=Path(__file__).resolve().parents[1]
meta=json.loads((ROOT/'.local/package-metadata.json').read_text(encoding='utf-8-sig'))
ids={n['id'] for n in meta['resolve']['nodes']}
out=ROOT/'licenses/third-party'; out.mkdir(parents=True,exist_ok=True)
index=['# Third-party Rust components', '', 'Locked Windows dependency graph; source package license texts are retained below.', '']
missing=[]
for p in sorted(meta['packages'],key=lambda x:(x['name'],x['version'])):
    if p['id'] not in ids or not p.get('source'): continue
    folder=Path(p['manifest_path']).parent
    dest=out/(p['name']+'-'+p['version']); dest.mkdir(exist_ok=True)
    files=[f for f in folder.iterdir() if f.is_file() and f.name.lower().startswith(('license','licence','copying','notice','copyright','unlicense'))]
    # Some published crates omit their repository-root licenses; use pinned, fetched texts.
    extra=ROOT/'packaging/extra-licenses'/(p['name']+'-'+p['version'])
    if extra.exists(): files.extend(f for f in extra.iterdir() if f.is_file())
    if not files: missing.append(p['name']+'-'+p['version'])
    for f in files: shutil.copy2(f,dest/f.name)
    attribution=f"{p['name']} {p['version']}\nLicense: {p.get('license')}\nAuthors: {', '.join(p.get('authors',[]))}\nRepository: {p.get('repository')}\n"
    (dest/'COMPONENT.txt').write_text(attribution,encoding='utf-8')
    index.append(f"- {p['name']} {p['version']} — {p.get('license')} — {p.get('repository')}")
(ROOT/'licenses/THIRD-PARTY-NOTICES.md').write_text('\n'.join(index)+'\n',encoding='utf-8')
if missing: raise SystemExit('Missing license texts: '+', '.join(missing))
print('Third-party notices complete:',len(index)-4,'components')
