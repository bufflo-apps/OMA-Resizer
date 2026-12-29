"use strict";
const T = window.__TAURI__;
const invoke = T ? T.core.invoke : null;
const THEMES = ["black","dark-green","navy","dark-gray","caramel","light-gray","slate","beige-pink","lavender","clean-white"];
const I18N = {
  en:{addFiles:"Add Files",addFolder:"Add Folder",subfolders:"Include sub-folders",remove:"Remove",clear:"Clear",add:"Add",
    pathPh:"Type a file or folder path and press Enter (or drag & drop here)",file:"File",size:"Size",orig:"Original",result:"Result",
    outName:"Output name",empty:"Drop image files or folders here, or add them above.",resize:"Resize",mode:"Mode",
    mLong:"Longest side (px)",mWidth:"Width (px)",mHeight:"Height (px)",mPercent:"Percent (%)",mExact:"Exact W×H (center crop)",mNone:"Keep original size",
    value:"Value",value2:"Exact height (px)",upscale:"Allow enlarging small images",
    crop:"Center crop ratio",cropNone:"No crop",cropCustom:"Custom…",cropW:"Crop width ratio",cropH:"Crop height ratio",
    output:"Output",format:"Format",keepFmt:"Keep original",
    quality:"Quality (JPG/AVIF)",targetKb:"Target size KB (0 = off)",bg:"Background for transparency (JPG/BMP)",
    fmtHint:"PNG/WebP/AVIF/TIFF keep transparency. Animated GIF/WebP becomes a still image. AVIF can be saved, not opened.",
    dest:"Save folder (empty = same folder)",overwrite:"Overwrite existing files (off = never overwrite)",
    naming:"File name",prefix:"Prefix",suffix:"Suffix",numbering:"Add numbering _001",numStart:"Start number",
    watermark:"Watermark",wmText:"Text (letters/digits, empty = none)",wmPos:"Position",wmColor:"Color",
    wmWhite:"White text",wmBlack:"Black text",wmOpacity:"Opacity %",wmSize:"Size %",
    posTl:"Top left",posTc:"Top center",posTr:"Top right",posMl:"Middle left",posMc:"Center",posMr:"Middle right",
    posBl:"Bottom left",posBc:"Bottom center",posBr:"Bottom right",
    perf:"Speed / memory",workers:"Parallel workers (0 = auto)",maxMem:"Memory cap MB (0 = none)",
    preset:"Preset",presetPick:"Apply preset",presetNamePh:"New preset name",presetSave:"Save",presetDelete:"Delete",
    run:"Convert",converting:"Converting…",cancel:"Cancel",drop:"Drop to add"},
  ko:{addFiles:"파일 추가",addFolder:"폴더 추가",subfolders:"하위 폴더 포함",remove:"빼기",clear:"비우기",add:"추가",
    pathPh:"파일/폴더 경로 입력 후 Enter (또는 끌어다 놓기)",file:"파일",size:"용량",orig:"원래",result:"결과",
    outName:"결과 이름",empty:"이미지 파일이나 폴더를 끌어다 놓거나 위에서 추가하세요.",resize:"크기 조절",mode:"방식",
    mLong:"긴 쪽 (px)",mWidth:"너비 (px)",mHeight:"높이 (px)",mPercent:"퍼센트 (%)",mExact:"정확히 W×H (가운데 자르기)",mNone:"원래 크기 유지",
    value:"값",value2:"정확한 높이 (px)",upscale:"작은 이미지 확대 허용",
    crop:"가운데 자르기 비율",cropNone:"자르지 않음",cropCustom:"직접 입력…",cropW:"자르기 가로 비율",cropH:"자르기 세로 비율",
    output:"저장",format:"형식",keepFmt:"원래 형식",
    quality:"품질 (JPG/AVIF)",targetKb:"목표 용량 KB (0 = 끔)",bg:"투명 배경색 (JPG/BMP)",
    fmtHint:"PNG/WebP/AVIF/TIFF는 투명도를 유지합니다. 움직이는 GIF/WebP는 정지 이미지가 됩니다. AVIF는 저장만 되고 열기는 안 됩니다.",
    dest:"저장 폴더 (비우면 같은 폴더)",overwrite:"기존 파일 덮어쓰기 (끄면 절대 안 덮음)",
    naming:"파일 이름",prefix:"접두",suffix:"접미",numbering:"번호 붙이기 _001",numStart:"시작 번호",
    watermark:"워터마크",wmText:"글자 (영문/숫자, 비우면 없음)",wmPos:"위치",wmColor:"색",
    wmWhite:"흰 글자",wmBlack:"검은 글자",wmOpacity:"투명도 % (100=진하게)",wmSize:"크기 %",
    posTl:"왼쪽 위",posTc:"가운데 위",posTr:"오른쪽 위",posMl:"왼쪽 가운데",posMc:"정가운데",posMr:"오른쪽 가운데",
    posBl:"왼쪽 아래",posBc:"가운데 아래",posBr:"오른쪽 아래",
    perf:"속도 / 메모리",workers:"병렬 작업 수 (0 = 자동)",maxMem:"메모리 상한 MB (0 = 없음)",
    preset:"프리셋",presetPick:"프리셋 적용",presetNamePh:"새 프리셋 이름",presetSave:"저장",presetDelete:"삭제",
    run:"변환 실행",converting:"변환 중…",cancel:"취소",drop:"놓으면 추가돼요"}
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
  renderPresets();
}
function cropRatio(){
  const v = $("crop").value;
  if (!v) return [0,0];
  if (v === "custom") return [+$("cropW").value||0, +$("cropH").value||0];
  const p = v.split(":"); return [+p[0]||0, +p[1]||0];
}
function opts(){
  const [cw, ch] = cropRatio();
  return { mode:$("mode").value, value:+$("value").value||0, value2:+$("value2").value||0,
    allow_upscale:$("upscale").checked,
    format:$("format").value, quality:+$("quality").value||88,
    target_kb:+$("targetKb").value||0, crop_w:cw, crop_h:ch, bg:$("bg").value,
    watermark:$("watermark").value, wm_position:$("wmPos").value,
    wm_opacity:Math.max(0,Math.min(100,+$("wmOpacity").value||0)),
    wm_size:+$("wmSize").value||100, wm_color:$("wmColor").value,
    prefix:$("prefix").value, suffix:$("suffix").value, number:$("number").checked,
    number_start:+$("numStart").value||1, dest_dir:$("dest").value, overwrite:$("overwrite").checked,
    workers:+$("workers").value||0, max_memory_mb:+$("maxMem").value||0 };
}
function croppedSize(w,h,o){
  const rw = o.mode==="exact" ? o.value : o.crop_w;
  const rh = o.mode==="exact" ? o.value2 : o.crop_h;
  if(!rw||!rh) return [w,h];
  let cw=w, ch=Math.floor(w*rh/rw);
  if(ch>h){ ch=h; cw=Math.floor(h*rw/rh); }
  return [Math.max(1,Math.min(w,cw)), Math.max(1,Math.min(h,ch))];
}
function targetSize(w,h,o){
  if(!w||!h) return [w,h];
  if(o.mode==="exact") return (o.value&&o.value2) ? [o.value,o.value2] : [w,h];
  [w,h] = croppedSize(w,h,o);
  if(!o.value) return [w,h];
  let s = o.mode==="long"?o.value/Math.max(w,h):o.mode==="width"?o.value/w:o.mode==="height"?o.value/h:o.mode==="percent"?o.value/100:1;
  if(!o.allow_upscale && s>1) s=1;
  return [Math.max(1,Math.round(w*s)), Math.max(1,Math.round(h*s))];
}
function demoPlan(){
  const o = opts();
  plans = items.map((it,i)=>{
    const [ow,oh] = targetSize(it.width,it.height,o);
    let ext = o.format || it.name.split(".").pop().toLowerCase();
    ext = ext.replace("jpeg","jpg").replace("tif","tiff");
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
let thumbsLoading = false;
async function loadThumbs(){
  if(!invoke || thumbsLoading) return;
  const todo = items.slice(0,200).filter(it => !thumbs[it.path]);
  if(!todo.length) return;
  thumbsLoading = true;
  const job = window.OMAProgress.start(lang==="ko" ? "미리보기 불러오기" : "Loading thumbnails", todo[0].name);
  let done = 0, failed = 0, next = 0;
  // 4 parallel thumbnail loads; the Rust side disk-caches each one.
  async function worker(){
    while(next < todo.length){
      const it = todo[next++];
      if(thumbs[it.path]) { done++; continue; }
      thumbs[it.path] = "";
      try{ thumbs[it.path] = await invoke("thumbnail",{path:it.path, maxMemoryMb:+$("maxMem").value||0});
        const tr=document.querySelector(`#rows tr[data-i="${items.indexOf(it)}"] td`);
        if(tr) tr.innerHTML = `<img src="${thumbs[it.path]}">`;
      }catch(e){ failed++; }
      done++;
      job.progress(done, todo.length, it.name);
    }
  }
  await Promise.all([worker(),worker(),worker(),worker()]);
  // Memory cap for the in-page thumbnail cache: keep the newest 200.
  const keys = Object.keys(thumbs);
  if(keys.length > 200) keys.slice(0, keys.length-200).forEach(k=>delete thumbs[k]);
  job.done(`${done} / ${todo.length}` + (failed ? ` · failed ${failed}` : ""));
  thumbsLoading = false;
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
["mode","value","value2","upscale","crop","cropW","cropH","format","quality","targetKb","bg","dest","overwrite",
 "prefix","suffix","number","numStart","watermark","wmPos","wmColor","wmOpacity","wmSize","workers","maxMem"]
  .forEach(id=>$(id).addEventListener("input",refreshPlan));
$("lang").onchange = e=>{ lang=e.target.value; applyLang(); };
$("theme").innerHTML = THEMES.map(t=>`<option value="${t}">${t}</option>`).join("");
const savedTheme = localStorage.getItem("omaresizer-theme") || "caramel";
document.documentElement.dataset.theme = savedTheme; $("theme").value = savedTheme;
$("theme").onchange = e=>{ document.documentElement.dataset.theme=e.target.value; localStorage.setItem("omaresizer-theme",e.target.value); };

// ---- Presets: built-ins + user presets saved in localStorage ----
const BUILTIN_PRESETS = {
  "Web 1920 JPG": {mode:"long",value:1920,value2:1080,upscale:false,crop:"",format:"jpg",quality:85,targetKb:0,suffix:"_web"},
  "Web 1280 WebP": {mode:"long",value:1280,value2:720,upscale:false,crop:"",format:"webp",quality:85,targetKb:0,suffix:"_web"},
  "SNS 1080x1080": {mode:"exact",value:1080,value2:1080,upscale:false,crop:"",format:"jpg",quality:90,targetKb:0,suffix:"_sns"},
  "Story 1080x1920": {mode:"exact",value:1080,value2:1920,upscale:false,crop:"",format:"jpg",quality:90,targetKb:0,suffix:"_story"},
  "Thumbnail 800": {mode:"long",value:800,value2:600,upscale:false,crop:"",format:"jpg",quality:82,targetKb:0,suffix:"_thumb"},
  "Small AVIF 1600": {mode:"long",value:1600,value2:1200,upscale:false,crop:"",format:"avif",quality:60,targetKb:300,suffix:"_small"},
  "Mail under 500KB": {mode:"long",value:1600,value2:1200,upscale:false,crop:"",format:"jpg",quality:85,targetKb:500,suffix:"_mail"}
};
function userPresets(){
  try { return JSON.parse(localStorage.getItem("omaresizer-presets") || "{}"); } catch(e){ return {}; }
}
function currentPreset(){
  const o = opts();
  return {mode:o.mode,value:o.value,value2:o.value2,upscale:o.allow_upscale,
    crop:$("crop").value,cropW:+$("cropW").value||4,cropH:+$("cropH").value||5,
    format:o.format,quality:o.quality,targetKb:o.target_kb,bg:o.bg,
    prefix:o.prefix,suffix:o.suffix,number:o.number,numStart:o.number_start,
    watermark:o.watermark,wmPos:o.wm_position,wmOpacity:o.wm_opacity,wmSize:o.wm_size,wmColor:o.wm_color,
    dest:o.dest_dir,overwrite:o.overwrite,workers:o.workers,maxMem:o.max_memory_mb};
}
function applyPreset(p){
  if(!p) return;
  const set=(id,v)=>{ if(v!==undefined && $(id)) $(id).value=v; };
  const chk=(id,v)=>{ if(v!==undefined && $(id)) $(id).checked=!!v; };
  set("mode",p.mode); set("value",p.value); set("value2",p.value2); chk("upscale",p.upscale);
  set("crop",p.crop); set("cropW",p.cropW); set("cropH",p.cropH);
  set("format",p.format); set("quality",p.quality); set("targetKb",p.targetKb); set("bg",p.bg);
  set("prefix",p.prefix); set("suffix",p.suffix); chk("number",p.number); set("numStart",p.numStart);
  set("watermark",p.watermark); set("wmPos",p.wmPos); set("wmOpacity",p.wmOpacity);
  set("wmSize",p.wmSize); set("wmColor",p.wmColor);
  set("dest",p.dest); chk("overwrite",p.overwrite); set("workers",p.workers); set("maxMem",p.maxMem);
  refreshPlan();
}
function renderPresets(){
  const sel = $("preset"); if(!sel) return;
  const cur = sel.value;
  const mine = Object.keys(userPresets());
  sel.innerHTML = `<option value="">${lang==="ko"?"— 선택 —":"— choose —"}</option>` +
    Object.keys(BUILTIN_PRESETS).map(n=>`<option value="b:${esc(n)}">${esc(n)}</option>`).join("") +
    mine.map(n=>`<option value="u:${esc(n)}">★ ${esc(n)}</option>`).join("");
  sel.value = cur;
}
$("preset").onchange = e=>{
  const v = e.target.value; if(!v) return;
  const name = v.slice(2);
  applyPreset(v.startsWith("b:") ? BUILTIN_PRESETS[name] : userPresets()[name]);
};
$("presetSave").onclick = ()=>{
  const name = $("presetName").value.trim();
  if(!name){ window.OMAProgress.toast(lang==="ko"?"프리셋 이름을 입력하세요":"Type a preset name","info",I18N[lang].preset); return; }
  const all = userPresets(); all[name] = currentPreset();
  localStorage.setItem("omaresizer-presets", JSON.stringify(all));
  $("presetName").value = ""; renderPresets(); $("preset").value = "u:"+name;
  window.OMAProgress.toast(name,"done",I18N[lang].presetSave);
};
$("presetDelete").onclick = ()=>{
  const v = $("preset").value;
  if(!v.startsWith("u:")){ window.OMAProgress.toast(lang==="ko"?"내 프리셋만 지울 수 있어요":"Only your own presets can be deleted","info",I18N[lang].preset); return; }
  const all = userPresets(); delete all[v.slice(2)];
  localStorage.setItem("omaresizer-presets", JSON.stringify(all));
  renderPresets();
};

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
    const summary = `Done ${r.done}, failed ${r.failed}${r.cancelled?", cancelled":""}${r.workers_used?` · workers ${r.workers_used}`:""}`;
    $("summary").textContent = summary +
      ((r.warnings||[]).length ? "\n"+r.warnings.slice(0,8).join("\n") : "") +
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
