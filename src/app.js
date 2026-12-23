"use strict";
const T = window.__TAURI__;
const invoke = T ? T.core.invoke : null;
const THEMES = ["black","dark-green","navy","dark-gray","caramel","light-gray","slate","beige-pink","lavender","clean-white"];
const I18N = {
  en:{addFiles:"Add Files",addFolder:"Add Folder",subfolders:"Include sub-folders",remove:"Remove",clear:"Clear",add:"Add",
    pathPh:"Type a file or folder path and press Enter (or drag & drop here)",file:"File",size:"Size",orig:"Original",result:"Result",
    outName:"Output name",empty:"Drop image files or folders here, or add them above.",resize:"Resize",mode:"Mode",
    mLong:"Longest side (px)",mWidth:"Width (px)",mHeight:"Height (px)",mPercent:"Percent (%)",mNone:"Keep original size",
    value:"Value",upscale:"Allow enlarging small images",output:"Output",format:"Format",keepFmt:"Keep original",
    quality:"JPEG quality",dest:"Save folder (empty = same folder)",overwrite:"Overwrite existing files (off = never overwrite)",
    naming:"File name",prefix:"Prefix",suffix:"Suffix",numbering:"Add numbering _001",numStart:"Start number",
    watermark:"Watermark",wmText:"Text (letters/digits, empty = none)",run:"Convert",converting:"Converting…",cancel:"Cancel",drop:"Drop to add"},
  ko:{addFiles:"파일 추가",addFolder:"폴더 추가",subfolders:"하위 폴더 포함",remove:"빼기",clear:"비우기",add:"추가",
    pathPh:"파일/폴더 경로 입력 후 Enter (또는 끌어다 놓기)",file:"파일",size:"용량",orig:"원래",result:"결과",
    outName:"결과 이름",empty:"이미지 파일이나 폴더를 끌어다 놓거나 위에서 추가하세요.",resize:"크기 조절",mode:"방식",
    mLong:"긴 쪽 (px)",mWidth:"너비 (px)",mHeight:"높이 (px)",mPercent:"퍼센트 (%)",mNone:"원래 크기 유지",
    value:"값",upscale:"작은 이미지 확대 허용",output:"저장",format:"형식",keepFmt:"원래 형식",
    quality:"JPEG 품질",dest:"저장 폴더 (비우면 같은 폴더)",overwrite:"기존 파일 덮어쓰기 (끄면 절대 안 덮음)",
    naming:"파일 이름",prefix:"접두",suffix:"접미",numbering:"번호 붙이기 _001",numStart:"시작 번호",
    watermark:"워터마크",wmText:"글자 (영문/숫자, 비우면 없음)",run:"변환 실행",converting:"변환 중…",cancel:"취소",drop:"놓으면 추가돼요"}
};
let lang = localStorage.getItem("omaresizer-lang") || "en";
let items = [], plans = [], selected = new Set(), thumbs = {};
const $ = id => document.getElementById(id);
const esc = s => String(s).replace(/[&<>"']/g, c => ({"&":"&amp;","<":"&lt;",">":"&gt;",'"':"&quot;","'":"&#39;"}[c]));
const fmtSize = n => n > 1048576 ? (n/1048576).toFixed(1)+" MB" : n > 1024 ? Math.round(n/1024)+" KB" : n+" B";

function applyLang(){
  document.querySelectorAll("[data-i18n]").forEach(el => { const k = el.dataset.i18n; if (I18N[lang][k]) el.textContent = I18N[lang][k]; });
  document.querySelectorAll("[data-i18n-ph]").forEach(el => { el.placeholder = I18N[lang][el.dataset.i18nPh] || el.placeholder; });
  $("lang").value = lang; localStorage.setItem("omaresizer-lang", lang);
}
function opts(){
  return { mode:$("mode").value, value:+$("value").value||0, allow_upscale:$("upscale").checked,
    format:$("format").value, quality:+$("quality").value||88, watermark:$("watermark").value,
    prefix:$("prefix").value, suffix:$("suffix").value, number:$("number").checked,
    number_start:+$("numStart").value||1, dest_dir:$("dest").value, overwrite:$("overwrite").checked };
}
function targetSize(w,h,o){
  if(!w||!h||!o.value) return [w,h];
  let s = o.mode==="long"?o.value/Math.max(w,h):o.mode==="width"?o.value/w:o.mode==="height"?o.value/h:o.mode==="percent"?o.value/100:1;
  if(!o.allow_upscale && s>1) s=1;
  return [Math.max(1,Math.round(w*s)), Math.max(1,Math.round(h*s))];
}
function demoPlan(){
  const o = opts();
  plans = items.map((it,i)=>{
    const [ow,oh] = targetSize(it.width,it.height,o);
    const ext = o.format || it.name.split(".").pop().toLowerCase().replace("jpeg","jpg");
    const stem = it.name.replace(/\.[^.]+$/,"");
    const num = o.number ? "_"+String(o.number_start+i).padStart(3,"0") : "";
    return {src:it.path,name:it.name,dest_name:o.prefix+stem+o.suffix+num+"."+ext,width:it.width,height:it.height,out_width:ow,out_height:oh,size:it.size};
  });
}
let planErrorShown = false;
async function refreshPlan(){
  if (invoke && items.length) {
    try { plans = await invoke("plan_items",{items,opts:opts()}); planErrorShown = false; }
    catch(e){ demoPlan();
      if (!planErrorShown){ planErrorShown = true;
        window.OMAProgress.toast(String(e), "fail", lang==="ko" ? "미리보기 계산" : "Preview plan"); } }
  }
  else demoPlan();
  render();
}
function render(){
  $("empty").style.display = items.length ? "none" : "block";
  $("rows").innerHTML = plans.map((p,i)=>`<tr data-i="${i}" class="${selected.has(i)?"sel":""}">
    <td>${thumbs[p.src]?`<img src="${thumbs[p.src]}">`:""}</td>
    <td>${esc(p.name)}<div class="dir">${esc(items[i]?items[i].dir:"")}</div></td>
    <td>${fmtSize(p.size)}</td><td>${p.width}×${p.height}</td><td>→</td>
    <td><b>${p.out_width}×${p.out_height}</b></td><td>${esc(p.dest_name)}</td></tr>`).join("");
  document.querySelectorAll("#rows tr").forEach(tr=>tr.onclick=e=>{
    const i=+tr.dataset.i;
    if(e.ctrlKey||e.metaKey){ selected.has(i)?selected.delete(i):selected.add(i); }
    else if(e.shiftKey && selected.size){ const a=Math.min(...selected); for(let k=a;k<=i;k++)selected.add(k); }
    else { selected=new Set([i]); }
    render();
  });
  $("status").textContent = items.length ? `${items.length} files` : "";
  $("run").disabled = !items.length;
  loadThumbs();
}
async function loadThumbs(){
  if(!invoke) return;
  const todo = items.slice(0,200).filter(it => !thumbs[it.path]);
  if(!todo.length) return;
  const job = window.OMAProgress.start(lang==="ko" ? "미리보기 불러오기" : "Loading thumbnails", todo[0].name);
  let done = 0, failed = 0;
  for(const it of todo){
    if(thumbs[it.path]) { done++; continue; }
    thumbs[it.path] = "";
    job.progress(done, todo.length, it.name);
    try{ thumbs[it.path] = await invoke("thumbnail",{path:it.path});
      const tr=document.querySelector(`#rows tr[data-i="${items.indexOf(it)}"] td`);
      if(tr) tr.innerHTML = `<img src="${thumbs[it.path]}">`;
    }catch(e){ failed++; }
    done++;
  }
  job.done(`${done} / ${todo.length}` + (failed ? ` · failed ${failed}` : ""));
}
async function addPaths(paths){
  paths = (paths || []).filter(Boolean);
  if(!paths.length) return;
  const job = window.OMAProgress.start(lang==="ko" ? "파일 찾기" : "Collecting files", paths.join(", "));
  if(invoke){
    try {
      const found = await invoke("collect_paths",{paths,recursive:$("recursive").checked});
      const have = new Set(items.map(i=>i.path));
      const added = found.filter(i=>!have.has(i.path));
      items = items.concat(added);
      job.done(`${found.length} found · ${items.length} total`);
    } catch(e){ job.fail(String(e)); return; }
  } else {
    job.fail(lang==="ko" ? "데모에서는 실제 파일을 추가할 수 없어요" : "Demo mode cannot add real files");
    return;
  }
  selected.clear(); await refreshPlan();
}
async function pick(kind){
  // No dialog plugin: path input is the picker; focus it with a hint.
  const home = invoke ? await invoke("home_dir").catch(()=> "~") : "~";
  $("pathInput").value = kind==="folder" ? home+"/Pictures" : home+"/Pictures/";
  $("pathInput").focus(); $("pathInput").select();
}
$("addFiles").onclick = ()=>pick("file");
$("addFolder").onclick = ()=>pick("folder");
$("addPath").onclick = ()=>{ addPaths([$("pathInput").value.trim()]); };
$("pathInput").addEventListener("keydown",e=>{ if(e.key==="Enter") addPaths([$("pathInput").value.trim()]); });
$("removeSel").onclick = ()=>{ items = items.filter((_,i)=>!selected.has(i)); selected.clear(); refreshPlan(); };
$("clearAll").onclick = ()=>{ items=[]; selected.clear(); refreshPlan(); };
["mode","value","upscale","format","quality","dest","overwrite","prefix","suffix","number","numStart","watermark"]
  .forEach(id=>$(id).addEventListener("input",refreshPlan));
$("lang").onchange = e=>{ lang=e.target.value; applyLang(); };
$("theme").innerHTML = THEMES.map(t=>`<option value="${t}">${t}</option>`).join("");
const savedTheme = localStorage.getItem("omaresizer-theme") || "caramel";
document.documentElement.dataset.theme = savedTheme; $("theme").value = savedTheme;
$("theme").onchange = e=>{ document.documentElement.dataset.theme=e.target.value; localStorage.setItem("omaresizer-theme",e.target.value); };

let pollTimer = null;
$("run").onclick = async ()=>{
  if(!invoke){ window.OMAProgress.toast(lang==="ko" ? "데모에서는 변환할 수 없어요" : "Demo mode cannot convert", "fail", I18N[lang].run); return; }
  if(!items.length){ window.OMAProgress.toast(lang==="ko" ? "먼저 파일을 추가하세요" : "Add files first", "info", I18N[lang].run); return; }
  $("progress").hidden = false; $("barFill").style.width = "0%";
  pollTimer = setInterval(async ()=>{
    try{ const s = await invoke("job_status");
      const pct = s.total ? Math.round(s.done/s.total*100) : 0;
      $("barFill").style.width = s.total ? pct+"%" : "38%";
      $("progText").textContent = s.total
        ? `${s.done} / ${s.total} (${pct}%) ${s.current || ""}`
        : `${s.done || 0} · ${s.current || ""} · Working… / 처리 중…`;
    }catch(e){}
  },150);
  try{
    const r = await invoke("convert_items",{items,opts:opts()});
    const summary = `Done ${r.done}, failed ${r.failed}${r.cancelled?", cancelled":""}`;
    $("summary").textContent = summary +
      (r.errors.length ? "\n"+r.errors.slice(0,8).join("\n") : "");
    window.OMAProgress.toast(summary + (r.errors.length ? " · " + r.errors[0] : ""),
      (r.failed || r.cancelled) ? "fail" : "done", I18N[lang].run);
    await refreshPlan();
  }catch(e){ $("summary").textContent = String(e);
    window.OMAProgress.toast(String(e), "fail", I18N[lang].run); }
  clearInterval(pollTimer); $("progress").hidden = true;
};
$("cancelBtn").onclick = ()=>{ if(invoke){ invoke("cancel_job");
  window.OMAProgress.toast(lang==="ko" ? "취소 요청했어요" : "Cancel requested", "info", I18N[lang].cancel); } };

// Drag & drop: Tauri native event gives real paths.
if (T && T.event) {
  T.event.listen("tauri://drag-enter", ()=>{ $("dropHint").hidden=false; });
  T.event.listen("tauri://drag-leave", ()=>{ $("dropHint").hidden=true; });
  T.event.listen("tauri://drag-drop", e=>{ $("dropHint").hidden=true; addPaths(e.payload.paths||[]); });
}
if (!invoke) {
  $("demoBadge").hidden = false;
  items = [
    {path:"/home/z/Pictures/IMG_2041.jpg",name:"IMG_2041.jpg",dir:"/home/z/Pictures",size:4823441,width:6000,height:4000},
    {path:"/home/z/Pictures/IMG_2042.jpg",name:"IMG_2042.jpg",dir:"/home/z/Pictures",size:3911200,width:6000,height:4000},
    {path:"/home/z/Pictures/trip/sea.png",name:"sea.png",dir:"/home/z/Pictures/trip",size:8123400,width:4032,height:3024},
    {path:"/home/z/Pictures/trip/mountain.jpg",name:"mountain.jpg",dir:"/home/z/Pictures/trip",size:2103400,width:3840,height:2160},
    {path:"/home/z/Pictures/small.webp",name:"small.webp",dir:"/home/z/Pictures",size:184200,width:1200,height:800}
  ];
  $("dest").value = "~/Pictures/resized"; $("suffix").value = "_small"; $("watermark").value = "BUFFLO";
}
applyLang(); refreshPlan();
