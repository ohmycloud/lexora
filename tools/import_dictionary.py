#!/usr/bin/env python3
"""Download the documented snapshot, verify its identity, stream import, then validate."""
import hashlib,json,os,pathlib,subprocess,sys,urllib.request
root=pathlib.Path(__file__).resolve().parents[1]
manifest=json.loads((root/'data/source-manifest.json').read_text(encoding='utf-8'))
source=root/'.local/sources/zhwiktionary-20261201.jsonl.gz';source.parent.mkdir(parents=True,exist_ok=True)
if not source.exists():
    temporary=source.with_suffix('.download')
    urllib.request.urlretrieve(manifest['snapshot_url'],temporary)
    temporary.replace(source)
with source.open('rb') as stream:actual=hashlib.file_digest(stream,'sha256').hexdigest()
if actual!=manifest['snapshot_sha256']:raise SystemExit('Snapshot SHA-256 differs. Upstream URL is mutable; obtain the documented archive or review and version a new manifest before import.')
subprocess.run(['cargo','build','--release','-p','lexora-cli'],cwd=root,check=True)
cli=root/('target/release/lexora-cli.exe' if os.name=='nt' else 'target/release/lexora-cli')
subprocess.run([cli,'import-wiktionary',source,root/'.local/dictionary.sqlite',manifest['dataset']['version']],cwd=root,check=True)
subprocess.run([sys.executable,root/'tools/supplement_common.py'],cwd=root,check=True)
subprocess.run([cli,'supplement',root/'.local/dictionary.sqlite',root/'data/supplement.json'],cwd=root,check=True)
subprocess.run([cli,'verify',root/'.local/dictionary.sqlite'],cwd=root,check=True)
with (root/'.local/dictionary.presentation.json').open('w',encoding='utf-8') as report:
    subprocess.run([cli,'audit-presentation',root/'.local/dictionary.sqlite'],cwd=root,stdout=report,check=True)
