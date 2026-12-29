// Run with NODE_PATH pointing to an installed jsdom package. No private files or network.
const assert=require('node:assert/strict');
const fs=require('node:fs');const path=require('node:path');const {JSDOM}=require('jsdom');
const dir=path.join(__dirname,'../../mainline/rootfs/usr/share/inkhub/share');
const script=fs.readFileSync(path.join(dir,'index.js'),'utf8');
const fixture={href:'/',uri_prefix:'/',allow_upload:true,allow_delete:true,paths:[
 {name:'<img src=x onerror=alert(1)>.epub',path_type:'File',size:2300,mtime:1},
 {name:'Example book.epub',path_type:'File',size:100,mtime:1},
 {name:'Books',path_type:'Dir',mtime:1}
]};
function setup(data=fixture){
 const html=fs.readFileSync(path.join(dir,'index.html'),'utf8').replace('__INDEX_DATA__',Buffer.from(JSON.stringify(data)).toString('base64'));
 const dom=new JSDOM(html,{url:'http://preview.invalid/',runScripts:'outside-only'});const w=dom.window;
 w.TextDecoder=TextDecoder;w.AbortSignal=AbortSignal;
 w.HTMLDialogElement.prototype.showModal=function(){this.open=true;};
 w.HTMLDialogElement.prototype.close=function(result){this.returnValue=result;this.open=false;this.dispatchEvent(new w.Event('close'));};
 const uploads=[];w.XMLHttpRequest=class {
  constructor(){this.upload={};uploads.push(this);}
  open(method,url){this.method=method;this.url=url;}
  setRequestHeader(){}
  send(file){this.file=file;}
  finish(status=201){this.status=status;this.onload();this.onloadend();}
  abort(){this.onabort();this.onloadend();}
 };
 const calls=[];w.fetch=async(url,options)=>{calls.push([url,options]);return options?.method==='HEAD'?{ok:false,status:404}:{ok:true,status:201}};
 w.eval(script);return{w,d:w.document,calls,uploads};
}
(async()=>{
 let {w,d,calls}=setup();
 assert.equal(d.querySelectorAll('#file-list tr').length,3);
 assert.equal(d.querySelector('#file-list .filename').textContent,'Books','folders come first');
 assert.equal(d.querySelectorAll('#file-list img').length,0,'filenames are text, not executable markup');
 const search=d.getElementById('filter');search.value='example';search.dispatchEvent(new w.Event('input'));
 assert.equal(d.querySelectorAll('#file-list tr').length,1);assert.equal(d.getElementById('count').textContent,'1 of 3 items');
 search.value='no match';search.dispatchEvent(new w.Event('input'));assert.equal(d.getElementById('empty').hidden,false);
 search.value='';search.dispatchEvent(new w.Event('input'));
 d.getElementById('new-folder').click();assert.equal(d.getElementById('prompt').open,true);
 d.getElementById('prompt-value').value='New folder';d.getElementById('prompt').close('confirm');await new Promise(r=>setImmediate(r));
 assert.equal(calls[0][1].method,'MKCOL');assert.equal(calls[0][0],'http://preview.invalid/New%20folder/');
 const rename=[...d.querySelectorAll('.menu button')].find(n=>n.textContent==='Rename');rename.click();
 d.getElementById('prompt-value').value='Renamed';d.getElementById('prompt').close('confirm');await new Promise(r=>setImmediate(r));
 assert.equal(calls[1][1].method,'HEAD');assert.equal(calls[2][1].method,'MOVE');assert.equal(calls[2][1].headers.Overwrite,'F');
 const remove=[...d.querySelectorAll('.menu button')].find(n=>n.textContent==='Delete');remove.click();
 d.getElementById('prompt').close('cancel');await new Promise(r=>setImmediate(r));assert.equal(calls.length,3,'cancel does not delete');
 const before=calls.length;w.fetch=async(url,options)=>{calls.push([url,options]);return{ok:true,status:200}};
 [...d.querySelectorAll('.menu button')].find(n=>n.textContent==='Rename').click();
 d.getElementById('prompt-value').value='Existing.epub';d.getElementById('prompt').close('confirm');await new Promise(r=>setImmediate(r));
 assert.equal(calls.length,before+1);assert.equal(calls.at(-1)[1].method,'HEAD');assert.match(d.getElementById('notice').textContent,/already in use/);
 w.close();
 ({w,d}=setup({...fixture,allow_upload:false,allow_delete:false}));
 assert.equal(d.getElementById('choose').disabled,true);assert.equal(d.getElementById('new-folder').hidden,true);assert.equal(d.querySelectorAll('.menu button').length,0);
 w.close();
 const tick=()=>new Promise(r=>setImmediate(r));
 let test=setup();({w,d,calls}=test);
 const input=d.getElementById('file-input');
 function upload(){Object.defineProperty(input,'files',{configurable:true,value:[new w.File(['test book'],'Upload.epub')]});input.dispatchEvent(new w.Event('change'));}
 upload();await tick();
 assert.equal(test.uploads.length,1);assert.equal(test.uploads[0].method,'PUT');
 assert.match(test.uploads[0].url,/\/\.inkhub-upload-/);
 assert.equal(d.querySelectorAll('#file-list tr').length,3,'partial file is not listed');
 test.uploads[0].finish();await tick();
 assert.deepEqual(calls.map(c=>c[1].method),['HEAD','HEAD','MOVE']);
 assert.equal(d.querySelectorAll('#file-list tr').length,4,'complete file appears after MOVE');
 assert.match(d.querySelector('#transfer-list small').textContent,/On your InkHub/);
 w.close();
 test=setup();({w,d,calls}=test);
 Object.defineProperty(d.getElementById('file-input'),'files',{value:[new w.File(['test'],'Failed.epub')]});
 d.getElementById('file-input').dispatchEvent(new w.Event('change'));await tick();
 test.uploads[0].finish(500);await tick();
 const button=d.querySelector('#transfer-list button');assert.equal(button.textContent,'Try again');
 button.click();await tick();assert.equal(button.textContent,'Cancel');assert.equal(button.hidden,false);
 button.click();await tick();assert.equal(test.uploads.length,2);
 assert.equal(calls.filter(c=>c[1].method==='MOVE').length,0,'cancel never promotes the staging file');
 assert.equal(d.querySelector('#transfer-list small').textContent,'Cancelled');
 w.close();
 test=setup();({w,d,calls}=test);
 let finishHead;w.fetch=(url,options)=>{calls.push([url,options]);return new Promise(resolve=>finishHead=resolve);};
 Object.defineProperty(d.getElementById('file-input'),'files',{value:[new w.File(['test'],'Cancelled.epub')]});
 d.getElementById('file-input').dispatchEvent(new w.Event('change'));
 d.querySelector('#transfer-list button').click();finishHead({ok:true,status:200});await tick();
 assert.equal(d.getElementById('prompt').open,false,'cancel during HEAD does not open duplicate dialog');
 assert.equal(test.uploads.length,0);w.close();
 ({w,d}=setup({href:'/',uri_prefix:'/',allow_upload:false,allow_delete:false,paths:[{name:'Books',path_type:'Dir'},{name:'Notes',path_type:'Dir'}]}));
 assert.equal(d.getElementById('dropzone').hidden,true,'shared root directs uploads into Books');
 assert.equal(d.getElementById('share-folders').hidden,false);
 assert.equal(d.getElementById('library-title').textContent,'Choose a folder');
 assert.equal(d.querySelectorAll('.row-actions details').length,0,'folders with no actions have no empty menu');
 ({w,d}=setup({href:'/Notes/',uri_prefix:'/',allow_upload:false,allow_delete:false,paths:[{name:'Export.md',path_type:'File',size:100}]}));
 assert.equal(d.getElementById('dropzone').hidden,true,'Notes is download only');
 assert.equal(d.querySelector('#share-folders [aria-current="page"]').textContent,'Notes');
 assert.equal(d.querySelector('.menu a').textContent,'Download');
 assert.equal(d.querySelector('.menu a').href,'http://preview.invalid/Notes/Export.md');
 assert.match(d.querySelector('.lede').textContent,/highlights and notes/);
 console.log('Wi-Fi Share UI: rendering, escaping, search, folders, collisions, staged uploads, retry/cancel and read-only controls passed.');
})().catch(e=>{console.error(e);process.exitCode=1;});
