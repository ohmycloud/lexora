#!/usr/bin/env python3
"""Collect locked Cargo dependency metadata and available upstream license files for release review."""
import json,pathlib,subprocess,shutil
root=pathlib.Path(__file__).resolve().parents[1]
output=root/'dist/legal';output.mkdir(parents=True,exist_ok=True)
metadata=json.loads(subprocess.check_output(['cargo','metadata','--format-version=1','--locked'],cwd=root))
records=[]
for p in metadata['packages']:
    if not p['source']:continue
    directory=pathlib.Path(p['manifest_path']).parent;name=p['name']+'-'+p['version']
    target=output/name;target.mkdir(exist_ok=True)
    licenses=[]
    for file in directory.iterdir():
        if file.is_file() and file.name.upper().startswith(('LICENSE','LICENCE','COPYING','NOTICE')):
            shutil.copy2(file,target/file.name);licenses.append(file.name)
    records.append({'name':p['name'],'version':p['version'],'license':p.get('license'),'license_file':p.get('license_file'),'repository':p.get('repository'),'included_files':licenses})
(output/'rust-dependencies.json').write_text(json.dumps(records,ensure_ascii=False,indent=2)+'\n',encoding='utf-8')
for name in ('content-licenses.md','privacy.md'):shutil.copy2(root/'docs'/name,output/name)
nsh=shutil.which('nsh')
nsh_root=pathlib.Path(nsh).resolve().parent.parent if nsh else pathlib.Path.home()/'.nsh'
shutil.copytree(root/'data/opencc',output/'opencc-1.1.9',dirs_exist_ok=True)
runtime_files=[]
if nsh_root.exists():
    for file in nsh_root.rglob('*'):
        if file.is_file() and file.name.upper().startswith(('LICENSE','LICENCE','COPYING','NOTICE')):
            relative=file.relative_to(nsh_root)
            target=output/'nsh-runtime'/relative;target.parent.mkdir(parents=True,exist_ok=True)
            shutil.copy2(file,target);runtime_files.append(str(relative))
(output/'nsh-runtime-files.json').write_text(json.dumps(runtime_files,indent=2)+'\n',encoding='utf-8')
notices=[]
for file in sorted(output.rglob('*')):
    if file.is_file() and file.name.upper().startswith(('LICENSE','LICENCE','COPYING','NOTICE')):
        notices.append('\n\n===== '+str(file.relative_to(output))+' =====\n'+file.read_text(encoding='utf-8',errors='replace'))
(output/'THIRD_PARTY_NOTICES.txt').write_text('Lexora third-party notices. Cargo metadata is in rust-dependencies.json.\n'+''.join(notices),encoding='utf-8')
print('Collected',len(records),'Cargo dependency records and',len(runtime_files),'NSH distribution notices. Review missing license files and binary coverage before release.')
