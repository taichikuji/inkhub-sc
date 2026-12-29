'use strict';
(() => {
  const $ = id => document.getElementById(id);
  const decode = text => JSON.parse(new TextDecoder().decode(Uint8Array.from(atob(text.trim()), c => c.charCodeAt(0))));
  let data;
  try { data = decode($('index-data').innerHTML); }
  catch (_) { $('notice').hidden = false; $('notice').textContent = 'This page could not load. Refresh it, or reopen Wi-Fi Share on your InkHub.'; return; }
  const directory = new URL(data.href, location.origin);
  if (!directory.pathname.endsWith('/')) directory.pathname += '/';
  const root = data.uri_prefix || '/';
  const segments = directory.pathname.slice(root.length).split('/').filter(Boolean).map(decodeURIComponent);
  const notesFolder = segments[0] === 'Notes';
  const folderRoot = !segments.length && !data.allow_upload && ['Books','Notes'].every(name => data.paths?.some(p => p.name === name));
  const sharedFolders = folderRoot || ['Books','Notes'].includes(segments[0]);
  if (sharedFolders) {
    $('share-folders').hidden = false;
    for (const link of $('share-folders').querySelectorAll('a')) {
      if (link.textContent === segments[0]) link.setAttribute('aria-current','page');
    }
  }
  if (notesFolder || folderRoot) {
    document.querySelector('.intro h1').textContent = notesFolder ? 'Your reading, kept close.' : 'Your books. Your notes.';
    document.querySelector('.intro .lede').textContent = notesFolder
      ? 'Download your highlights and notes. Export highlights from your book, or create a note in Notes, then find them here.'
      : 'Open Books to send and organise your reading. Open Notes to download your annotations.';
    $('dropzone').hidden = true;
  }
  let ascending = true, active = 0, queue = [], processing = false;
  const items = [];
  const urlFor = name => new URL(encodeURIComponent(name), directory).href;
  const isDir = file => file.path_type.endsWith('Dir');
  const size = n => { if (n == null) return '—'; if (n < 1024) return n + ' B'; const i = Math.min(3, Math.floor(Math.log(n)/Math.log(1024))); return (n/1024**i).toLocaleString(undefined,{maximumFractionDigits:1}) + ' ' + ['B','KB','MB','GB'][i]; };
  const el = (tag, text, cls) => { const node = document.createElement(tag); if(text != null) node.textContent = text; if(cls) node.className=cls; return node; };
  const say = text => { $('notice').textContent = text; $('notice').hidden = !text; };
  const error = response => response.status === 413 ? 'This file is too large for the available space.' : response.status === 507 ? 'Your InkHub is out of space.' : response.status === 403 ? 'This folder is read-only. Open Books to upload or organise files.' : response.status === 412 ? 'A file with this name already exists.' : 'The change could not be saved ('+response.status+'). Please try again.';
  async function request(url, options={}) { const response = await fetch(url,{...options,signal:AbortSignal.timeout(15000)}); if(!response.ok) throw Error(error(response)); return response; }
  async function unused(url) {
    const result=await fetch(url,{method:'HEAD',signal:AbortSignal.timeout(15000)});
    if(result.ok) throw Error('That name is already in use. Choose another name to keep both files.');
    if(result.status!==404) throw Error(error(result));
  }
  function ask(title, detail, value, action='Save') {
    return new Promise(resolve => {
      const dialog = $('prompt');
      if(dialog.open) { resolve(null); return; }
      $('prompt-title').textContent=title; $('prompt-detail').textContent=detail;
      $('prompt-label').hidden=value===null; $('prompt-value').value=value||'';
      $('prompt-error').textContent=''; $('prompt-confirm').textContent=action;
      dialog.returnValue='cancel';
      const validate = event => {
        if(event.submitter?.value !== 'confirm' || value===null) return;
        const name=$('prompt-value').value.trim();
        if(!name || name==='.' || name==='..' || /[\\/\x00-\x1f]/.test(name)) { event.preventDefault(); $('prompt-error').textContent='Choose a name without slashes or control characters.'; }
      };
      dialog.querySelector('form').addEventListener('submit',validate);
      dialog.addEventListener('close',()=>{ dialog.querySelector('form').removeEventListener('submit',validate); resolve(dialog.returnValue==='confirm' ? (value===null ? true : $('prompt-value').value.trim()) : null); },{once:true});
      dialog.showModal();
      if(value!==null) { $('prompt-value').focus(); $('prompt-value').select(); }
    });
  }
  function render() {
    const query=$('filter').value.toLocaleLowerCase();
    const all=[...(data.paths||[])].sort((a,b)=>Number(isDir(b))-Number(isDir(a)) || (ascending?1:-1)*a.name.localeCompare(b.name,undefined,{numeric:true,sensitivity:'base'}));
    const files=all.filter(f=>f.name.toLocaleLowerCase().includes(query));
    const body=$('file-list'); body.replaceChildren();
    for(const file of files) {
      const row=el('tr'), name=el('td'), link=el('a',null,'file');
      link.href=urlFor(file.name)+(isDir(file)?'/':'');
      const icon=el('span',isDir(file)?'DIR':file.name.split('.').pop().slice(0,5),'file-icon'); icon.setAttribute('aria-hidden','true');
      link.append(icon,el('span',file.name,'filename')); name.append(link); row.append(name,el('td',isDir(file)?'—':size(file.size),'size'));
      row.append(el('td',file.mtime ? new Date(file.mtime).toLocaleDateString(undefined,{day:'numeric',month:'short',year:'numeric'}):'—','date'));
      const actions=el('td',null,'row-actions'), details=el('details'), summary=el('summary','⋯'); summary.setAttribute('aria-label','Actions for '+file.name);
      const menu=el('div',null,'menu');
      if(!isDir(file)) { const download=el('a','Download'); download.href=urlFor(file.name); download.download=file.name; menu.append(download); }
      if(data.allow_upload && data.allow_delete) { const rename=el('button','Rename'); rename.onclick=async()=>{
        details.open=false; const value=await ask('Rename '+file.name,'Keep the file extension so your InkHub can open it.',file.name);
        if(!value || value===file.name) return;
        try { await unused(urlFor(value)+(isDir(file)?'/':'')); await request(link.href,{method:'MOVE',headers:{Destination:urlFor(value)+(isDir(file)?'/':''),Overwrite:'F'}}); file.name=value; render(); say('Renamed to '+value+'.'); } catch(e) { say(e.message); }
      }; menu.append(rename); }
      if(data.allow_delete) { const remove=el('button','Delete','delete'); remove.onclick=async()=>{
        details.open=false;
        if(!await ask('Delete '+file.name+'?',isDir(file)?'This removes the folder and everything inside it from your InkHub. It cannot be undone.':'This removes the file from your InkHub. It cannot be undone.',null,'Delete')) return;
        try { await request(link.href,{method:'DELETE'}); data.paths=data.paths.filter(f=>f!==file); render(); say('Deleted '+file.name+'.'); } catch(e) { say(e.message); }
      }; menu.append(remove); }
      if(menu.children.length) { details.append(summary,menu); actions.append(details); } row.append(actions); body.append(row);
    }
    $('count').textContent=query ? files.length+' of '+all.length+' items' : all.length+' '+(all.length===1?'item':'items');
    $('empty').hidden=files.length!==0;
    $('empty').querySelector('h3').textContent=query?'Nothing by that name.':notesFolder?'Your reading notes belong here.':'Room for your next favourite.';
    $('empty').querySelector('p').textContent=query?'Try another name or clear the search.':notesFolder?'Export highlights from your book, or create a note in Notes, then find them here.':'Add a book above to get started.';
    $('sort-name').textContent='Name '+(ascending?'↓':'↑');
  }
  function breadcrumbs() {
    const nav=$('breadcrumbs');nav.replaceChildren();const home=el('a',sharedFolders?'Your InkHub':'Library');home.href=root;nav.append(home);
    const names=directory.pathname.slice(root.length).split('/').filter(Boolean);let path=root;
    for(const name of names) { path+=name+'/';nav.append(el('span','/'));const a=el('a',decodeURIComponent(name));a.href=path;nav.append(a); }
    if(folderRoot) $('library-title').textContent='Choose a folder';
    if(names.length) $('library-title').textContent=decodeURIComponent(names[names.length-1]);
  }
  function cancellable(item) {
    item.button.textContent='Cancel';item.button.hidden=false;
    item.button.onclick=()=>{ item.cancelled=true; item.xhr?.abort(); item.done=true;item.status.textContent='Cancelled';item.button.hidden=true; };
  }
  function transfer(file) {
    const row=el('li'), name=el('span',file.name,'transfer-name'), status=el('small','Waiting'), progress=el('progress'), button=el('button','Cancel','quiet');
    progress.max=100;progress.value=0;row.append(name,button,progress,status);$('transfer-list').append(row);$('transfers').hidden=false;
    const item={file,row,status,progress,button,done:false,cancelled:false,xhr:null};items.push(item);
    cancellable(item);
    return item;
  }
  async function send(item) {
    if(item.cancelled) return;
    let target=urlFor(item.file.name);
    const staging=urlFor('.inkhub-upload-'+Date.now()+'-'+Math.random().toString(16).slice(2));
    item.status.textContent='Checking destination…';
    try {
      const head=await fetch(target,{method:'HEAD',signal:AbortSignal.timeout(15000)});
      if(item.cancelled) return;
      if(head.ok) {
        const name=await ask('Keep both files','A file named '+item.file.name+' is already here. Choose a new name for this upload.',item.file.name.replace(/(\.[^.]+)?$/, ' (copy)$1'),'Upload');
        if(!name) { item.cancelled=true;item.status.textContent='Skipped';item.done=true;item.button.hidden=true;return; }
        target=urlFor(name);
        const exists=await fetch(target,{method:'HEAD',signal:AbortSignal.timeout(15000)});
        if(exists.status!==404) throw Error(exists.ok?'That name is already in use. Try again with another name.':error(exists));
      } else if(head.status!==404) throw Error(error(head));
      if(item.cancelled) return;
      await new Promise((resolve,reject)=>{
        const xhr=new XMLHttpRequest();item.xhr=xhr;active++;xhr.open('PUT',staging);xhr.timeout=0;xhr.setRequestHeader('If-None-Match','*');
        let idle=setTimeout(()=>xhr.abort(),60000);const touch=()=>{clearTimeout(idle);idle=setTimeout(()=>xhr.abort(),60000);};
        xhr.upload.onprogress=e=>{touch();if(e.lengthComputable){item.progress.value=Math.round(e.loaded/e.total*100);item.status.textContent=size(e.loaded)+' of '+size(e.total);}};
        xhr.onload=()=>xhr.status>=200&&xhr.status<300?resolve():reject(Error(error(xhr)));
        xhr.onerror=()=>reject(Error('Connection lost. Keep Wi-Fi Share open and try again.'));
        xhr.onabort=()=>reject(Error(item.cancelled?'Cancelled':'The transfer stopped responding. Try again.'));
        xhr.onloadend=()=>{clearTimeout(idle);active--;item.xhr=null;};xhr.send(item.file);
      });
      if(item.cancelled) throw Error('Cancelled');
      item.button.hidden=true;
      item.status.textContent='Saving to your library…';
      await unused(target);
      await request(staging,{method:'MOVE',headers:{Destination:target,Overwrite:'F'}});
      item.done=true;item.progress.value=100;item.status.textContent='On your InkHub · '+size(item.file.size);item.button.hidden=true;
      const name=decodeURIComponent(new URL(target).pathname.split('/').pop());data.paths=data.paths.filter(f=>f.name!==name);data.paths.push({name,size:item.file.size,mtime:Date.now(),path_type:'File'});render();
    } catch(e) {
      fetch(staging,{method:'DELETE',signal:AbortSignal.timeout(5000)}).catch(()=>{});
      item.done=true;item.status.textContent=e.message;item.button.textContent='Try again';item.button.hidden=item.cancelled;
      item.button.onclick=()=>{item.done=false;item.cancelled=false;cancellable(item);queue.push(item);process();};
    }
  }
  async function process() { if(processing)return;processing=true;while(queue.length) await send(queue.shift());processing=false; }
  function add(files) { if(!data.allow_upload)return;for(const file of files) { if(file.name && !file.webkitRelativePath?.includes('/'))queue.push(transfer(file));else say('Choose files inside the folder, or create a folder below first.'); }process(); }
  $('choose').onclick=()=>$('file-input').click();$('file-input').onchange=e=>{add(e.target.files);e.target.value='';};
  let dragDepth=0;const drop=$('dropzone');
  document.addEventListener('dragover',e=>{e.preventDefault();});
  drop.addEventListener('dragenter',e=>{e.preventDefault();dragDepth++;drop.classList.add('drag');});
  drop.addEventListener('dragleave',()=>{if(--dragDepth<=0)drop.classList.remove('drag');});
  document.addEventListener('drop',e=>{e.preventDefault();dragDepth=0;drop.classList.remove('drag');const entries=[...e.dataTransfer.items];if(entries.some(i=>i.webkitGetAsEntry?.()?.isDirectory)){say('Open the folder and choose its files, or create a matching folder below first.');return;}add(e.dataTransfer.files);});
  $('filter').oninput=render;$('sort-name').onclick=()=>{ascending=!ascending;render();};
  $('new-folder').onclick=async()=>{ const name=await ask('A new folder','Give your books a little room of their own.','', 'Create folder');if(!name)return;try {await request(urlFor(name)+'/',{method:'MKCOL'});data.paths.push({name,path_type:'Dir',mtime:Date.now()});render();say('Created '+name+'.');}catch(e){say(e.message);} };
  $('clear-transfers').onclick=()=>{for(const item of items)if(item.done)item.row.remove();$('transfers').hidden=!$('transfer-list').children.length;};
  $('share-address').textContent=location.origin+root;
  $('copy-address').onclick=async()=>{try { await navigator.clipboard.writeText(location.origin+root);$('copy-address').textContent='Copied';}catch(_){const range=document.createRange();range.selectNodeContents($('share-address'));getSelection().removeAllRanges();getSelection().addRange(range);say('Address selected. Press Command-C on Mac or Ctrl-C on Windows to copy.');}};
  window.addEventListener('beforeunload',e=>{if(active||queue.length||processing){e.preventDefault();e.returnValue='';}});
  $('choose').disabled=!data.allow_upload;$('new-folder').hidden=!data.allow_upload;
  breadcrumbs();render();
})();
