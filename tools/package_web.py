#!/usr/bin/env python3
"""Build the NSH Web host and add versioned, atomic offline installation."""
import hashlib, json, os, pathlib, shutil, subprocess, sys
root=pathlib.Path(__file__).resolve().parents[1]
env=os.environ.copy()
env["PATH"]=str(root/".local/tooling/bin")+os.pathsep+env["PATH"]
if sys.platform=='darwin':
    toolchain=pathlib.Path.home()/'.rustup/toolchains/stable-aarch64-apple-darwin/bin/rustc'
    if toolchain.exists():env['RUSTC']=str(toolchain)
    for key,tool in [('CC_wasm32_unknown_unknown','clang'),('AR_wasm32_unknown_unknown','llvm-ar')]:
        llvm=pathlib.Path('/opt/homebrew/opt/llvm/bin')/tool
        if llvm.exists():env[key]=str(llvm)
subprocess.run(['nsh','package','apps/client','--target','web','--out','dist/web'],cwd=root,env=env,check=True)
p=root/'dist/web/Lexora'
subprocess.run([sys.executable, str(root/'tools/third_party.py')],cwd=root,env=env,check=True)
shutil.copy2(root/'dist/legal/THIRD_PARTY_NOTICES.txt', p/'THIRD_PARTY_NOTICES.txt')
html=(p/'index.html').read_text(encoding='utf-8').replace('<html lang="en">','<html lang="zh-CN">')
for suffix in ('.gz','.br'):(p/('index.html'+suffix)).unlink(missing_ok=True)
html=html.replace('</head>','<link rel="manifest" href="./manifest.webmanifest"><meta name="theme-color" content="#315f51"></head>')
html=html.replace('</body>','<script src="./offline.js" defer></script></body>')
(p/'index.html').write_text(html,encoding='utf-8')
(p/'manifest.webmanifest').write_text(json.dumps({'id':'./','name':'Lexora · 词间','short_name':'词间','lang':'zh-CN','start_url':'./','scope':'./','display':'standalone','background_color':'#f8f7f3','theme_color':'#315f51','icons':[{'src':'./icon.png','sizes':'512x512','type':'image/png','purpose':'any maskable'}]}),encoding='utf-8')
(p/'icon.png').write_bytes((root/'apps/client/assets/icon.png').read_bytes())
(p/'offline.js').write_text('''if ('serviceWorker' in navigator) {
  navigator.serviceWorker.register('./sw.js').then(reg => {
    const offer=()=>{if(!reg.waiting || !navigator.serviceWorker.controller)return;
      const button=document.createElement('button');button.textContent='新版本已就绪 · 保存草稿后更新';
      Object.assign(button.style,{position:'fixed',bottom:'80px',right:'16px',padding:'12px',zIndex:9999,background:'#315f51',color:'white',borderRadius:'8px'});
      button.onclick=()=>reg.waiting.postMessage('ACTIVATE');document.body.append(button);};
    offer();reg.addEventListener('updatefound',()=>reg.installing.addEventListener('statechange',offer));
    let refreshing=false;navigator.serviceWorker.addEventListener('controllerchange',()=>{if(!refreshing){refreshing=true;location.reload();}});
  }).catch(error=>console.warn('离线安装未完成',error));
}''',encoding='utf-8')
files=sorted('./'+f.relative_to(p).as_posix() for f in p.rglob('*') if f.is_file() and f.suffix not in ('.gz','.br') and f.name not in ('sw.js',))
version=hashlib.sha256(b''.join((p/f[2:]).read_bytes() for f in files)).hexdigest()[:16]
(p/'sw.js').write_text('const CACHE="lexora-'+version+'";const FILES='+json.dumps(files)+''';
self.addEventListener('install',event=>event.waitUntil((async()=>{const cache=await caches.open(CACHE);await cache.addAll(FILES);})()));
self.addEventListener('message',event=>{if(event.data==='ACTIVATE')self.skipWaiting();});
self.addEventListener('activate',event=>event.waitUntil((async()=>{for(const key of await caches.keys()){if(key.startsWith('lexora-')&&key!==CACHE)await caches.delete(key);}await self.clients.claim();})()));
self.addEventListener('fetch',event=>{
 const url=new URL(event.request.url);if(event.request.method!=='GET'||url.origin!==self.location.origin||url.pathname.includes('/api/'))return;
 const scope=new URL(self.registration.scope).pathname;const relative='./'+url.pathname.slice(scope.length);
 if(!FILES.includes(relative)&&event.request.mode!=='navigate')return;
 event.respondWith((async()=>{const cache=await caches.open(CACHE);
  if(event.request.mode==='navigate'){try{return await fetch(event.request);}catch{return await cache.match('./index.html');}}
  return (await cache.match(event.request))||fetch(event.request);
 })());
});''',encoding='utf-8')
print('Offline package:',p,'version',version,'precache files',len(files))
