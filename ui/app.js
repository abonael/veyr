// Veyr launcher. The page shows what the Rust core reports and what it will really start.
// Many translated terms come from the VODKA 0.8.1 language files (src/locales, GPL-3.0-or-later).
const $=id=>document.getElementById(id);
const names={en:'English',ar:'العربية',fr:'Français',es:'Español',de:'Deutsch',it:'Italiano','pt-BR':'Português (Brasil)',pl:'Polski',ru:'Русский',tr:'Türkçe',ja:'日本語',ko:'한국어','zh-CN':'简体中文','zh-TW':'繁體中文'};
let lang='en',pending=false,busy='',active='',game=false,valid=false,stage=0,queue=[],failure='',picked=null;
let cfg={},pc={gpu:'',cpu:''},installed={},catalog={mods:[],slots:[],sources:[]},cache={},session=null,previous=null,ready1=false,frame=null,peak=0,task=null,note='',find='',info='',toastTimer;
let tab='Settings';const sub={Settings:'Graphics',System:'Health'};
/** T(English, ...values). The build fails when a language lacks one of these. */
const T=(key,...v)=>(lang==='en'?key:catalogs[lang]?.[key]??key).replace(/\{(\d)\}/g,(_,i)=>v[i]);
const iso=s=>'\u2066'+s+'\u2069',list=a=>a.join(lang==='ar'?'، ':/^(ja|zh)/.test(lang)?'、':', '),num=n=>Number(n).toLocaleString(lang==='ar'?'en':lang);

function sendMessage(op,data={}){
 if(!window.__TAURI__)return;
 return window.__TAURI__.core.invoke('dispatch',{message:{op,...data}}).then(m=>{if(m)receive(m)}).catch(e=>receive({event:'error',message:String(e)}))
}
setInterval(()=>{if(!pending&&(busy||active||game)&&window.__TAURI__){pending=true;sendMessage('poll').finally(()=>pending=false)}},700);
function languageMenu(el){
 if(!el.length)for(const [id,label] of Object.entries(names))el.add(new Option(label,id));
 el.value=lang;el.onchange=()=>{cfg.lang=el.value;save()}
}
const post=(...a)=>sendMessage(...a);
const esc=s=>String(s).replace(/[&<>"]/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;'})[c]);
function add(parent,tag,cls='',text=''){const e=document.createElement(tag);if(cls)e.className=cls;if(text!=='')e.textContent=text;parent.append(e);return e}
function btn(parent,text,fn,cls='',key){const b=add(parent,'button',('btn '+cls).trim());b.type='button';add(b,'span','',text);b.onclick=fn;if(key)b.dataset.key=key;return b}
function notify(s){$('toast').textContent=s;$('toast').hidden=false;move($('toast'),[{opacity:0,transform:'translateY(16px)'},{opacity:1,transform:'none'}],240);clearTimeout(toastTimer);toastTimer=setTimeout(()=>$('toast').hidden=true,5200)}
const svg=d=>`<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="square" aria-hidden="true"><path d="${d}"/></svg>`;
const icons={yes:svg('m3 8.5 3 3 7-7'),no:svg('M8 3v6M8 12.4v.2'),back:svg('M10.500 3 5.500 8l5 5'),next:svg('M5.500 3l5 5-5 5')};

/* ---- What this card runs. Mirrors core/src/tuning.rs. ---- */
const nvidia=()=>pc.vendor===4318,rtx=()=>nvidia()&&/RTX/.test(pc.gpu);
function series(g=pc.gpu||''){
 if(!g.includes('RTX'))return 0;if(/Blackwell/.test(g))return 50;if(/Ada/.test(g))return 40;if(/Quadro/.test(g))return 20;if(/RTX\s*A/.test(g))return 30;
 const m=/RTX\s*([2345]0)\d\d(?!\d)/.exec(g);return m?+m[1]:0
}
const upscaler=()=>{const s=cfg.scale;return s&&s!=='off'&&installed[s]&&(s!=='dlss'||rtx())?s:'off'};
const isDlss=v=>/^[234]x$/.test(v);
const unlock=v=>isDlss(v)&&(series()===20||series()===30||series()===40&&v!=='2x');
/** Packages a frame-generation choice still needs. */
const int8=()=>installed.int8&&cfg.int8!==false&&(series()===20||series()===30);
const lacks=v=>(isDlss(v)?['streamline',...(unlock(v)&&!int8()?['mfg']:[])]:v==='off'?[]:[v]).filter(id=>!installed[id]);
function frameNow(){
 const a=cfg.fg||'off';if(a==='off'||upscaler()==='off')return 'off';
 if(a==='xess'&&installed.xess)return a;
 if(isDlss(a)&&series()&&!lacks(a).length)return a;
 if(isDlss(a)&&series()===40&&installed.streamline)return '2x';
 return installed.fsr?'fsr':installed.xess?'xess':'off'
}
const frameName=v=>v==='off'?T('Off'):iso(isDlss(v)?'DLSS\u00a0'+v[0]+'×':v==='fsr'?'FSR\u00a02×':'XeSS\u00a02×');
const times=v=>v==='off'?1:isDlss(v)?+v[0]:2;
/* A steady rate counts what the screen shows. The base rate behind it is the target split by the generated frames. */
const ratio={'ultra performance':'0.3333333333333333',performance:'0.5',balanced:'0.58',quality:'0.6666666666666666'};
const steadyBase=(n,t)=>Math.max(20,Math.floor(n/t));
/** What this PC renders before generated frames: the last session if it ran with these settings, else an estimate. */
function reach(){
 const run=session?.run,at=k=>(run||'').match(new RegExp(' '+k+'=(.+?)(?= \\w+=|$)'))?.[1],up=upscaler(),guess=pc.reach||30;
 if(run&&session.fps.length>=8&&at('resolution')===cfg.resolution&&at('upscaler')===up&&(up==='off'||at('scale')===ratio[cfg.quality])&&at('light')===String(!!cfg.light)){
  const low=[...session.fps].sort((a,b)=>a-b)[Math.floor(session.fps.length/4)],held=+at('base');
  // At its own cap the session says nothing about how much more there was.
  return low>=held*.95?{fps:Math.max(held,guess),measured:held>=guess}:{fps:Math.round(low),measured:true}
 }
 return {fps:guess,measured:false}
}
/** Chooses the fewest generated frames that bring the target within reach. */
function steadyPlan(n){
 const can=upscaler()==='off'&&!installed.dlss&&!installed.fsr?['off']:['off',...(rtx()&&!lacks('2x').length?['2x']:[]),...(installed.fsr?['fsr']:[]),...(installed.xess?['xess']:[]),...(rtx()?['3x','4x'].filter(v=>!lacks(v).length):[])];
 const ok=can.filter(v=>v==='off'||n/times(v)>=30),fps=reach().fps,t=ok.map(times).sort((a,b)=>a-b),need=t.find(x=>n/x<=fps)??t.at(-1);
 return ok.find(v=>v===cfg.fg&&times(v)===need)||ok.find(v=>times(v)===need)
}
function setSteady(n){
 if(n){const fg=steadyPlan(n);if(fg!=='off'&&upscaler()==='off')cfg.scale=rtx()&&installed.dlss?'dlss':'fsr';cfg.fg=fg}
 cfg.steady=n;save()
}
/** The light profile keeps what it replaces, so turning it off brings it back. */
function setLight(on){
 const keys=[...manual,'series','preset'];
 if(on){cfg.heavy=Object.fromEntries(keys.map(k=>[k,cfg[k]]));Object.assign(cfg,{series:'S',preset:'Custom',resolution:cfg.resolution==='1280x720'?cfg.resolution:'1920x1080',scale:rtx()&&installed.dlss?'dlss':installed.fsr?'fsr':'off',quality:'performance',textures:'Low',draw:40,ped:30,traffic:30,memory:'auto',pacing:true})}
 else if(cfg.heavy){Object.assign(cfg,cfg.heavy);delete cfg.heavy}
 cfg.light=on;if(cfg.steady)return setSteady(cfg.steady)
}
const autoCap=()=>(frameNow()==='off'?pc.base:pc.base2)||40,cap=()=>cfg.steady?steadyBase(cfg.steady,times(frameNow())):cfg.cap==='auto'?autoCap():+cfg.cap||60;
const libs={host:'Veyr Host',agility:'Direct3D 12 Agility SDK',vc:'Visual C++ x64',dlss:'DLSS',fsr:'FSR',xess:'XeSS 3.0.2',streamline:'Streamline',mfg:'Universal MFG-Unlocker 1.7.3',int8:'DLSS INT8 Accelerator 0.4.3',rr:'DLSS Ray Reconstruction',warp:'Reflex 2 Frame Warp',sdl:'SDL 3'};
const required=['host','agility','vc'];
const fits=id=>required.includes(id)||installed[id]||['fsr','xess','sdl'].includes(id)||rtx()&&(id!=='mfg'||series()<50)&&(id!=='int8'||series()===20||series()===30);
const suited=()=>[...required,...(rtx()?['dlss','streamline',...(series()<50?['mfg']:[])]:[]),'fsr','sdl'];

/* ---- Presets ---- */
const looks=[['MAX FPS',()=>T('Max FPS'),()=>T('Highest FPS for 8 GB GPUs. Softer image.')],['Performance',()=>T('Performance'),()=>T('Smooth FPS with clean visuals.')],['Balanced',()=>T('Balanced'),()=>T('Best mix of sharpness and FPS.')],['Quality',()=>T('Quality'),()=>T('Full draw distance, crowds, and sharp upscaling.')],['Custom',()=>T('Custom'),()=>T('Your own mix of the settings below.')]];
const manual=['resolution','scale','quality','textures','draw','ped','traffic'];
const remember=()=>{cfg.custom=Object.fromEntries(manual.map(k=>[k,cfg[k]]))};
function applyPreset(){
 if(cfg.preset==='Custom'){if(cfg.custom)for(const k of manual)cfg[k]=cfg.custom[k]??cfg[k];return}
 const pro=cfg.series==='Pro',roomy=pc.ram>=24&&pc.vram>=12,X=cfg.series==='X'||pro,low=pc.ram<=16;
 const r=(pro?{'MAX FPS':[720,'performance','Low',50,40,30],Performance:[1080,'performance','Medium',70,60,50],Balanced:[roomy?1440:1080,roomy?'balanced':'quality',roomy?'High':'Medium',90,70,60],Quality:[roomy?2160:1440,'quality',roomy?'High':'Medium',100,80,70]}
 :{'MAX FPS':[720,'ultra performance','Low',40,30,30],Performance:[X?1080:720,'performance',X?'Medium':'Low',60,50,40],Balanced:[1080,'balanced',X?'High':'Medium',X?90:low?60:70,X?80:low?50:60,X?70:low?40:50],Quality:[X?1440:1080,'quality',X?'High':'Medium',X?100:90,X?90:80,X?90:70]})[cfg.preset];
 Object.assign(cfg,{resolution:({720:'1280x720',1080:'1920x1080',1440:'2560x1440',2160:'3840x2160'})[r[0]],quality:r[1],textures:r[2],draw:r[3],ped:r[4],traffic:r[5],scale:rtx()&&installed.dlss?'dlss':installed.fsr?'fsr':'off'})
}
const modest=()=>/GTX/i.test(pc.gpu)||pc.vram<=6||pc.threads<8;
function tune(quiet){
 if(cfg.preset==='Custom')remember();
 Object.assign(cfg,{series:!modest()&&pc.vram>=12&&pc.ram>=24&&pc.threads>=12?'X':'S',preset:pc.vram<8||modest()?'Performance':'Balanced',reflex:nvidia()?'on':'off',pacing:true,hud:cfg.hud??true,memory:'auto',cap:'auto'});
 applyPreset();cfg.steady=0;
 cfg.fg=modest()||pc.vram<8||pc.ram<16?'off':rtx()&&installed.dlss&&!lacks('2x').length?'2x':installed.fsr?'fsr':installed.xess?'xess':'off';
 cfg.light=false;delete cfg.heavy;if(pc.vram<=6||modest())setLight(true);
 save();if(!quiet)notify(T('Recommended settings applied.'))
}
function save(){render();post('save',{data:cfg})}
function set(k,v){
 cfg[k]=v;
 if(cfg.light&&(k==='preset'||k==='series')){cfg.light=false;delete cfg.heavy}
 if(k==='preset'||k==='series'){if(k==='series'&&cfg.preset==='Custom'){remember();cfg.preset='Balanced'}applyPreset()}
 else if(manual.includes(k)){cfg.preset='Custom';if(!cfg.light)remember()}
 save()
}

/* ---- Shell ---- */
const tabs={Settings:()=>T('Settings'),Saves:()=>T('Saves'),Mods:()=>T('Mods'),System:()=>T('System')};
const subs={Settings:{Graphics:()=>T('Graphics'),Display:()=>T('Display'),Game:()=>T('Game'),Launcher:()=>T('Launcher')},System:{Health:()=>T('Health'),Runtimes:()=>T('Runtimes'),Tools:()=>T('Frame time')}};
/** Every page, in the order the two rows of tabs show them. */
const places=Object.keys(tabs).flatMap(t=>subs[t]?Object.keys(subs[t]).map(p=>[t,p,subs[t][p]]):[[t,'',tabs[t]]]);
const mode=q=>({quality:T('Quality'),balanced:T('Balanced'),performance:T('Performance'),'ultra performance':T('Ultra Performance')})[q];
const consoleName=s=>s==='Pro'?'PS5 Pro':'Series '+s;
const ready=()=>valid&&required.every(k=>installed[k]);
function go(id,s){tab=id;if(s)sub[id]=s;find='';info='';if(id==='Saves'||id==='Mods')post('catalog');render();$('canvas').scrollTop=0}
function under(bar,box){const b=$(box).querySelector('[aria-current]');bar.style.opacity=b?1:0;if(b)Object.assign(bar.style,{transform:`translateX(${b.offsetLeft}px)`+(bar.className==='slab'?' skewX(var(--sk))':''),width:b.offsetWidth+'px'})}
function slide(){under($('nav').firstChild,'nav');under($('under'),'subs')}
/** One row of tabs. Buttons are kept between draws so the block under them can slide. */
function strip(n,items,now,open){
 for(const b of n.querySelectorAll('button'))if(!items.some(([k])=>b.dataset.key==='go-'+k))b.remove();
 for(const [k,name,...to] of items){
  let b=n.querySelector(`[data-key="go-${k}"]`);
  if(!b){b=add(n,'button');b.type='button';b.dataset.key='go-'+k;
   b.onkeydown=e=>{const rtl=document.dir==='rtl'?-1:1,d=e.key==='ArrowRight'?rtl:e.key==='ArrowLeft'?-rtl:0;if(!d)return;e.preventDefault();const all=[...n.querySelectorAll('button')];all[(all.indexOf(b)+d+all.length)%all.length].focus()}}
  b.onclick=()=>open(...to);b.textContent=name;if(k===now)b.setAttribute('aria-current','page');else b.removeAttribute('aria-current')
 }
}
function menu(){
 $('nav').ariaLabel=T('Settings');$('subs').ariaLabel=tabs[tab]();
 strip($('nav'),Object.keys(tabs).map(t=>[t,tabs[t](),t]),tab,t=>go(t));
 strip($('subs'),subs[tab]?Object.keys(subs[tab]).map(p=>[tab+p,subs[tab][p](),tab,p]):[],tab+(sub[tab]||''),go)
}
/** Where each selected block was before the page was drawn again, so it can slide from there. */
let spots={},spoke='',shown='',at=0,noted='',flipped='';
const calm=matchMedia('(prefers-reduced-motion:reduce)');
/** One short movement. Nothing here loops, so an open launcher costs the game nothing. */
const move=(el,frames,ms=200,more={})=>calm.matches||document.hidden?null:el.animate(frames,{duration:ms,easing:'cubic-bezier(.2,.8,.2,1)',...more});
/** Slides a page in from the side the menu moved to. A changed option never replays this. */
function arrive(){
 const page=stage>0?'setup'+stage:find?'find':tab+(sub[tab]||''),n=stage>0?100+stage:places.findIndex(([t,p])=>t===tab&&(!p||sub[t]===p));
 if(page===shown||find||document.body.classList.contains('boot')){if(!document.body.classList.contains('boot')){shown=page;at=n}return}
 const d=n<at?-1:1,wait=greet(),left=shown.startsWith('setup')&&!stage,x=stage>0?(document.dir==='rtl'?-28:28)*d:0,y=stage>0?0:14*d;shown=page;at=n;
 if(left){move($('top'),[{transform:'translateY(-100%)'},{transform:'none'}],420);move($('bar'),[{transform:'translateY(100%)'},{transform:'none'}],420)}
 move($('title'),[{opacity:0,transform:`translate(${x}px,${y/2}px)`},{}],240,{delay:wait,fill:'backwards'});
 const parts=[...$('page').querySelectorAll('#presets,.part>*,.wizard>*:not(.tongues),.tongues>*,#pane>p,#pane>.note')].slice(0,24);
 parts.forEach((e,i)=>move(e,[{opacity:0,transform:`translate(${x}px,${y}px)`},{opacity:1,transform:'none'}],300,{delay:wait+i*(stage?26:22),fill:'backwards'}))
}
/** The first page: the blue wall slides in, the mark draws itself, then the steps come one by one. Returns how long the page waits. */
let greeted=false;
function greet(){
 if(stage!==1||greeted||calm.matches||document.hidden)return 0;greeted=true;
 const soft='cubic-bezier(.2,.8,.2,1)',side=document.dir==='rtl'?1:-1,el=$('intro');
 el.querySelector('.wall').animate([{translate:side*110+'%'},{translate:'none'}],{duration:620,easing:soft});
 $('hello').querySelectorAll('path').forEach((p,i)=>p.animate([{clipPath:'inset(0 0 100% 0)'},{clipPath:'inset(0)'}],{duration:380,delay:300+i*120,easing:soft,fill:'backwards'}));
 $('hello').querySelector('b').animate([{opacity:0,transform:'translateX(-14px)'},{opacity:1,transform:'none'}],{duration:320,delay:560,easing:soft,fill:'backwards'});
 [...$('steps').children].forEach((e,i)=>e.animate([{opacity:0,transform:`translateX(${side*30}px)`},{opacity:1,transform:'none'}],{duration:340,delay:420+i*80,easing:soft,fill:'backwards'}));
 $('go').animate([{opacity:0},{opacity:1}],{duration:300,delay:700,fill:'backwards'});
 // A click or key goes straight to the page.
 const skip=()=>{for(const a of document.getAnimations())try{a.finish()}catch{}};addEventListener('pointerdown',skip,{once:true});addEventListener('keydown',skip,{once:true});return 380
}
/** Counts up to a number when a session was measured. */
function count(el,to){if(calm.matches||document.hidden)return;const from=performance.now(),tick=t=>{const k=Math.min(1,(t-from)/700),e=1-(1-k)**3;el.textContent=Math.round(to*e);if(k<1&&el.isConnected)requestAnimationFrame(tick)};el.textContent=0;requestAnimationFrame(tick)}
let counted='';
function settle(){
 if(spoke!==lang+innerWidth){spoke=lang+innerWidth;spots={}}
 for(const g of document.querySelectorAll('[data-slide]')){
  const on=g.querySelector('[aria-checked=true]'),was=spots[g.dataset.slide];if(!on)continue;
  const now=spots[g.dataset.slide]=[on.offsetLeft,on.offsetTop,on.offsetWidth,on.offsetHeight],t=g.querySelector('.slab'),put=([x,y,w,h])=>Object.assign(t.style,{width:w+'px',height:h+'px',transform:`translate(${x}px,${y}px) skewX(var(--sk))`});
  // Start where the block was. Without this an unchanged option would grow from nothing on every redraw.
  t.style.transition='none';put(was||now);if(was&&was.join()!==now.join()){t.offsetWidth;t.style.transition='';put(now)}
 }
}
function render(){
 lang=Object.hasOwn(names,cfg.lang)?cfg.lang:systemLocale(navigator.languages);cfg.lang=lang;document.documentElement.lang=lang;document.documentElement.dir=document.dir=lang==='ar'?'rtl':'ltr';
 cfg.series??='S';cfg.preset??='Custom';cfg.windowMode??='borderless';cfg.reflex??='off';cfg.cap=String(cfg.cap??'auto');for(const k of ['draw','ped','traffic'])cfg[k]??=100;cfg.resolution??='1920x1080';cfg.quality??='balanced';cfg.textures??='Medium';cfg.scale??='off';cfg.fg??='off';
 if(cfg.textures==='Ultra')cfg.textures='High';if(!nvidia())cfg.reflex='off';
 const focus=document.activeElement?.dataset?.key,top=$('canvas').scrollTop,setup=stage>0;
 languageMenu($('language'));$('language').ariaLabel=T('Language');document.body.classList.toggle('setup',setup);
 const plain=setup||tab!=='Settings';document.body.classList.toggle('solo',!setup&&plain);$('search').hidden=plain;for(const k of ['actions','pane','lead','facts'])$(k).replaceChildren();
 const pane=$('pane');
 if(setup)wizard(pane);
 else{
  menu();$('title').textContent=headline();$('search').placeholder=T('Find a setting');$('search').ariaLabel=T('Search settings');if($('search').value!==find)$('search').value=find;
  ({Settings:settings,Saves:saves,Mods:mods,System:system})[tab](pane);bar();slide()
 }
 settle();arrive();
 const notes=[...pane.querySelectorAll('.note')],text=shown+notes.map(n=>n.textContent).join();if(notes.length&&noted&&text!==noted&&noted.startsWith(shown))for(const n of notes)move(n,[{opacity:0,transform:'translateY(-8px)'},{opacity:1,transform:'none'}],240);noted=text;flipped='';
 $('canvas').scrollTop=top;if(focus)document.querySelector(`[data-key="${CSS.escape(focus)}"]`)?.focus({preventScroll:true})
}
function headline(){
 if(tab!=='Settings'||sub.Settings!=='Graphics'||find)return places.find(([t,p])=>t===tab&&(!p||sub[t]===p))[2]();
 const n=/(?:RTX|GTX|RX|Arc)\s*.+/.exec(pc.gpu||'')?.[0]||pc.gpu||'';return n?T('Tuned for your {0}',iso(n)):T('Graphics')
}
function bar(){
 const p=$('play');p.disabled=game||!!busy;p.dataset.key='play';p.classList.toggle('word',game||!ready());p.lastChild.textContent=game?T('Playing'):!valid?T('Choose folder'):ready()?T('Play'):T('Install');
 p.onclick=()=>!valid?post('pick'):ready()?post('play'):installAll(required);
 $('state').textContent=game?T('Playing'):!valid?T('Choose your game folder'):ready()?T('Ready to play'):T('Setup required');
 const up=upscaler(),f=frameNow();
 $('plan').textContent=game&&frame&&!frame.pending?iso(Math.round(frame.value)+' FPS'):list([looks.find(l=>l[0]===cfg.preset)[1](),consoleName(cfg.series),iso(up==='off'?'TAAU':up.toUpperCase()),...(f==='off'?[]:[frameName(f)])]);
 const l=$('last');l.hidden=!session||game;l.dataset.key='last';if(session){l.replaceChildren();add(l,'small','',T('Last session'));const d=add(l,'div');for(const [v,n] of [[Math.round(middle(session.fps)),'FPS'],[session.hitches,T('Hitches')]]){const x=add(d,'span');add(x,'b','',v);x.append(' '+n)}l.onclick=()=>go('System','Health');const id=session.fps.join()+session.hitches;if(counted!==id&&!document.body.classList.contains('boot')){counted=id;const b=l.querySelectorAll('b');count(b[0],Math.round(middle(session.fps)));count(b[1],session.hitches)}}
 const left=game&&frame?.pending||0;peak=left?Math.max(peak,left):0;$('shader').hidden=!left;
 if(left){const pct=Math.floor((peak-left)/peak*100);$('shaderPct').textContent=pct+'%';$('shaderLeft').textContent=T('{0} left',num(left));$('shaderFill').style.width=pct+'%';$('shaderTrack').setAttribute('aria-valuenow',pct);$('shaderTrack').ariaLabel=T('Shader preparation')}
}

/* ---- Settings ---- */
function section(root,title){const s=add(root,'section','part');if(title)add(s,'h2','',title);return s}
function row(box,key,label,desc){
 const r=add(box,'div','row');r.id='row-'+key;r.role='group';r.ariaLabel=label;add(r,'span','name',label);r.dataset.find=label+' '+(desc||'');
 r.onpointerenter=r.onfocusin=()=>explain(key,label,desc);return add(r,'div','ctl')
}
/** Few options show side by side. A long list opens as a menu. */
function picker(box,k,label,desc,opts,{value=cfg[k],off,fn=v=>set(k,v),menu}={}){
 const c=row(box,k,label,desc);if(off)$('row-'+k).classList.add('off');
 if(menu){const s=add(c,'select');s.dataset.key=k;s.ariaLabel=label;s.disabled=!!off;for(const [v,n] of opts)s.add(new Option(n,v));s.value=value;s.onchange=()=>fn(s.value);return}
 choices(c,k,label,opts,value,fn,off)
}
/** Up to three options sit side by side on slanted blocks. More become one stepper with a dot for each. */
function choices(c,k,label,opts,value,fn,off){
 if(opts.length>3)return stepper(c,k,label,opts,value,fn,off);
 const g=add(c,'div','pick');g.role='radiogroup';g.ariaLabel=label;g.dataset.slide=k;add(g,'i','slab');
 opts.forEach(([v,n,dis])=>{const b=add(g,'button','',n);b.type='button';b.role='radio';b.dataset.key=k+'-'+v;b.disabled=!!off||!!dis;const on=v===value;b.setAttribute('aria-checked',String(on));b.tabIndex=on?0:-1;b.onclick=()=>fn(v);add(b,'i','bed')});
 if(!g.querySelector('[tabindex="0"]'))g.children[1].tabIndex=0;arrows(g)
}
function stepper(c,k,label,opts,value,fn,off){
 const at=opts.findIndex(o=>o[0]===value),g=add(c,'div','step');g.role='group';g.ariaLabel=label;
 const seek=d=>{let i=at+d;while(opts[i]?.[2])i+=d;return opts[i]},arrow=(d,icon,name)=>{const o=seek(d),b=add(g,'button');b.type='button';b.innerHTML=icon;b.ariaLabel=label+': '+name;b.dataset.key=k+(d<0?'-less':'-more');b.disabled=!!off||!o;b.onclick=()=>fn(o[0]);return b};
 arrow(-1,icons.back,T('Previous'));const m=add(g,'div');add(m,'b','',opts[at]?.[1]??'').ariaLive='polite';const dots=add(m,'span','dots');dots.ariaHidden='true';opts.forEach((o,i)=>add(dots,'i',i===at?'now':o[2]?'no':''));arrow(1,icons.next,T('Next'));
 // A step that reaches the end keeps the keyboard on the control.
 g.onkeydown=e=>{const rtl=document.dir==='rtl'?-1:1,d=e.key==='ArrowRight'?rtl:e.key==='ArrowLeft'?-rtl:0,o=d&&!off&&seek(d);if(!o)return;e.preventDefault();fn(o[0]);const n=['-more','-less'].map(x=>document.querySelector(`[data-key="${CSS.escape(k+x)}"]`)).find(b=>b&&!b.disabled);n?.focus()}
}
function arrows(g){g.onkeydown=e=>{const rtl=document.dir==='rtl'?-1:1,d={ArrowRight:rtl,ArrowLeft:-rtl,ArrowDown:1,ArrowUp:-1}[e.key];if(!d)return;e.preventDefault();const all=[...g.querySelectorAll('button:not(:disabled)')],n=all[(all.indexOf(document.activeElement)+d+all.length)%all.length];if(!n)return;const key=n.dataset.key;n.click();document.querySelector(`[data-key="${CSS.escape(key)}"]`)?.focus()}}
function toggle(box,k,label,desc,on,fn,{off}={}){const c=row(box,k,label,desc),i=add(c,'input','switch');i.type='checkbox';i.role='switch';i.checked=on;i.disabled=!!off;i.ariaLabel=label;i.dataset.key=k;if(flipped===k)i.classList.add('flip');i.onchange=()=>{flipped=k;fn(i.checked);save()}}
function slider(box,k,label,desc){
 const c=row(box,k,label,desc),i=add(c,'input','slide'),o=add(c,'output','',cfg[k]+'%');
 Object.assign(i,{type:'range',min:20,max:100,step:10,value:cfg[k],ariaLabel:label});i.dataset.key=k;const fill=()=>i.style.setProperty('--fill',(i.value-20)/80*100+'%');fill();i.oninput=()=>{o.textContent=i.value+'%';fill()};i.onchange=()=>set(k,+i.value)
}
function explain(key,label,desc){info=key;if($('helpname').textContent!==label)for(const e of [$('helpname'),$('helptext')])move(e,[{opacity:0,transform:'translateY(5px)'},{opacity:1,transform:'none'}],170);for(const r of document.querySelectorAll('.row.on'))r.classList.remove('on');$('row-'+key)?.classList.add('on');$('helpname').textContent=label;$('helptext').textContent=desc||''}
function callout(box,text,label,fn){const c=add(box,'div','note');add(c,'p','',text);if(label)btn(c,label,fn,'main','callout').disabled=!!busy||game}
function settings(pane){
 if(!tuned())btn($('actions'),T('Apply recommended settings'),()=>tune(),'','tune');
 const all={Graphics:graphics,Display:display,Game:gameRows,Launcher:launcherRows};
 if(find){for(const k in all)all[k](pane);const q=find.toLocaleLowerCase(lang);for(const r of pane.querySelectorAll('.row'))r.hidden=!r.dataset.find.toLocaleLowerCase(lang).includes(q);for(const s of pane.querySelectorAll('.part'))s.hidden=!s.querySelector('.row:not([hidden])');for(const c of pane.querySelectorAll('.note'))c.hidden=true;if(!pane.querySelector('.row:not([hidden])'))add(pane,'p','soft',T('No lines match.'))}
 else all[sub.Settings](pane);
 sheet(cfg.preset);
 const r=info&&$('row-'+info);if(r&&!r.hidden)r.onpointerenter();else if(sub.Settings==='Graphics'&&!find)about(cfg.preset);else pane.querySelector('.row:not([hidden])')?.onpointerenter()
}
const tuned=()=>cfg.memory!=='standard'&&(cfg.cap==='auto'||+cfg.cap<=autoCap())&&frameNow()===cfg.fg;
const about=()=>{explain('',T('Smoothness'),T('Holds the game at the rate you pick. Generated frames count toward it, and Veyr picks how many your GPU needs.'));info=''};
/** The values a preset would write, without choosing it. */
function preview(id){const keep=structuredClone(cfg);cfg.preset=id;applyPreset();const v=cfg;cfg=keep;return v}
function presets(){
 const g=add($('lead'),'div');g.id='presets';g.role='radiogroup';g.ariaLabel=T('Quality preset');g.dataset.slide='presets';add(g,'i','slab');
 for(const [id,name] of looks){const v=preview(id),on=cfg.preset===id,b=add(g,'button');b.type='button';b.role='radio';b.dataset.key='look-'+id;b.setAttribute('aria-checked',String(on));b.tabIndex=on?0:-1;add(b,'i','bed');add(b,'strong','',name());add(b,'small','',iso(v.resolution.split('x')[1]+'p')+(v.scale==='off'?'':' · '+mode(v.quality)));b.onclick=()=>{info='';set('preset',id)};b.onpointerenter=b.onfocus=()=>{about(id);sheet(id)};b.onpointerleave=b.onblur=()=>sheet(cfg.preset)}
 arrows(g)
}
/** Beside the settings: what the card held last time, and what the chosen or pointed-at preset sets. */
function sheet(id){
 const box=$('facts');box.replaceChildren();
 const card=previous?.card,room=previous?.budget||pc.vram*1024;
 if(card>0&&room>0){const c=add(box,'div','card'),g=add(c,'div','gauge'),full=Math.min(1,card/room),gb=n=>(n/1024).toFixed(1);add(g,'b','','VRAM');add(g,'span','',T('Last session')+' '+iso(gb(card)+' / '+gb(room)+' GB'));const m=add(c,'div','meter'+(full>.95?' full':''));add(m,'i').style.width=full*100+'%'}
 const l=looks.find(x=>x[0]===id),v=preview(id),c=add(box,'div','card'),d=(add(c,'strong','preset',l[1]()),add(c,'p','',l[2]()),add(c,'dl'));
 for(const [n,t] of [[T('Resolution'),v.resolution.replace('x',' × ')],[T('Upscaling mode'),v.scale==='off'?'TAAU':mode(v.quality)],[T('Texture quality'),T(v.textures)],[T('Draw distance'),v.draw+'%'],[T('Pedestrian density'),v.ped+'%'],[T('Traffic density'),v.traffic+'%']]){const x=add(d,'div');add(x,'dt','',n);add(add(x,'dd'),'bdi','',t)}
}
function smooth(root){
 const b=section(root,T('Smoothness'));
 toggle(b,'light',T('Optimize for weaker GPUs'),T('Lowers render resolution, textures, shadows, reflections, draw distance and crowds for the smoothest play. Turning it off brings your settings back.'),!!cfg.light,setLight);
 picker(b,'steady',T('Steady frame rate'),T('Holds the game at the rate you pick. Generated frames count toward it, and Veyr picks how many your GPU needs.'),[[0,T('Off')],...[30,60,90,120,144,165,240].map(n=>[n,iso(n)])],{value:cfg.steady||0,fn:setSteady});
 if(!cfg.steady)return;
 const need=cap(),at=reach();
 if(need>at.fps)callout(b,T('Your PC renders about {0} FPS and this rate needs {1}, so it will drop at times. You can still play with it.',iso(at.fps),iso(need))+' '+(at.measured?T('Measured in your last session.'):T('Estimated from your GPU and processor.')));
 if(pc.hz>1&&cfg.steady>pc.hz+1)callout(b,T('Your display runs at {0} Hz and can’t show more than that.',iso(pc.hz)))
}
function graphics(root){
 if(!find)presets();
 let b=section(root);choices(row(b,'console',T('Console quality'),T('Series S saves VRAM. Series X adds detail. PS5 Pro maxes visuals (12 GB+ VRAM).')),'series',T('Console quality'),['S','X','Pro'].map(v=>[v,consoleName(v)]),cfg.series,v=>set('series',v));
 if(cfg.series!=='S'&&pc.vram<12)callout(b,T('Likely too much for this GPU. Expect stutter or softer textures.')+' '+T('Needs 12 GB VRAM')+'.');
 b=section(root,T('Image quality'));
 picker(b,'scale',T('Upscaling'),T('Renders below your display resolution and rebuilds a sharp image from it. Auto picks the best method for your GPU. TAAU is the game’s own upscaler.'),[['off','TAAU'],['dlss','DLSS',!rtx()||!installed.dlss],['fsr','FSR',!installed.fsr]]);
 picker(b,'quality',T('Upscaling mode'),T('Lower modes render fewer pixels for higher frame rates. DLAA renders at full resolution for the sharpest image.'),['ultra performance','performance','balanced','quality'].map(v=>[v,mode(v)]),{off:upscaler()==='off'});
 picker(b,'textures',T('Texture quality'),T('Lower this if you run out of VRAM. Each step halves texture resolution.'),[['Low',T('Low')],['Medium',T('Medium')],['High',T('High')]]);
 b=section(root,T('Frame generation'));
 const s=series(),noUp=upscaler()==='off';
 picker(b,'fg',T('Frame generation'),T('Adds extra frames for smoother motion.')+'\n'+(noUp?T('Only when Upscaler is set to DLSS, FSR or Auto.'):s&&s<50?T('Enables DLSS frame generation on RTX 20, 30 and 40 series cards.')+'\n'+T('Controls still respond at the base frame rate, so 3× and 4× feel best from 40 FPS up.'):T('Controls still respond at the base frame rate, so 3× and 4× feel best from 40 FPS up.')),['off','fsr','xess','2x','3x','4x'].map(v=>[v,frameName(v),isDlss(v)&&!s]),{off:noUp});
 const miss=noUp?[]:lacks(cfg.fg);if(miss.length)callout(b,isDlss(cfg.fg)&&s<50?T('RTX 20/30/40 needs Streamline and MFG-Unlocker for DLSS Frame Generation. Until they\'re installed, the game uses FSR.'):T('Install {0} to use this option.',libs[miss[0]]),T('Install {0}',list(miss.map(i=>libs[i]))),()=>installAll(miss));
 if(installed.int8&&(s===20||s===30))toggle(b,'int8',T('DLSS INT8 acceleration'),T('Speeds up DLSS on RTX 20 and 30 series cards.'),cfg.int8!==false,v=>cfg.int8=v);
 picker(b,'cap',T('Frame rate limit'),T('A steady lower limit feels smoother than an unstable higher frame rate. 120 adds CPU load.'),[['auto',T('Auto')+' '+iso(`(${autoCap()})`)],...[...new Set([30,40,45,50,60,72,75,90,100,120,144,165,240,...(+cfg.cap?[+cfg.cap]:[]),...(cfg.steady?[cap()]:[])])].sort((x,y)=>x-y).map(n=>[String(n),iso(n+' FPS')])],{menu:true,off:!!cfg.steady,value:cfg.steady?String(cap()):cfg.cap});
 picker(b,'reflex','Reflex',T('The driver starts each frame as late as the card can take it, so your input shows sooner.'),[['off',T('Off')],['on',T('On')],['boost',T('On + Boost')]],{off:!nvidia()});
 smooth(root);
 b=section(root,T('Detail'));
 slider(b,'draw',T('Draw distance'),T('How far away the game draws detailed objects. Lowering it raises the frame rate, most in the city.'));slider(b,'ped',T('Pedestrian density'),T('Fewer pedestrians reduce CPU load in busy areas.'));slider(b,'traffic',T('Traffic density'),T('Fewer vehicles reduce CPU load in busy areas.'))
}
function display(root){
 const b=section(root,T('Screen'));
 picker(b,'resolution',T('Resolution'),T('Higher resolutions look sharper and use more video memory.'),['1280x720','1920x1080','2560x1440','3840x2160'].map(v=>[v,iso(v.replace('x',' × '))]));
 picker(b,'windowMode',T('Display mode'),T('Alt+Enter switches between them in game.'),[['borderless',T('Borderless')],['windowed',T('Windowed')]]);
 toggle(b,'hud',T('Performance overlay'),T('Press F9 in game for the performance overlay.'),cfg.hud!==false,v=>cfg.hud=v)
}
function gameRows(root){
 let b=section(root,T('Performance'));
 toggle(b,'pacing',T('Ease background work when frames slow'),T('When a frame runs long, shader work in the background waits so the game can catch up.'),cfg.pacing!==false,v=>cfg.pacing=v);
 toggle(b,'memory',T('Save system memory'),T('Keeps smaller caches. Recommended with 16 GB of RAM.'),cfg.memory!=='standard',v=>cfg.memory=v?'auto':'standard');
 b=section(root,T('Shaders'));
 picker(b,'warm',T('Shader preparation'),T('Auto prepares the shaders the game really uses. Full prepares every variant, which takes far longer and more memory.'),[['auto',T('Auto')],['full',T('Full')]],{value:cfg.forceFull?'full':'auto',fn:v=>set('forceFull',v==='full')});
 if(cache.compatible)toggle(b,'compat',T('Reuse the LARP shader cache'),T('Reads matching files from a LARP install on this PC. Nothing there is changed.'),cfg.compatibleCache!==false,v=>cfg.compatibleCache=v)
}
function launcherRows(root){
 let b=section(root,T('General'));
 const c=row(b,'folder',T('Game folder'),T('The folder with game_scarlett_master.exe.')+(cfg.folder?'\n'+iso(cfg.folder):''));star($('row-folder').firstChild);btn(c,valid?T('Change'):T('Choose folder'),()=>post('pick'),'','folder').disabled=game;
 picker(b,'langpick',T('Language'),'',Object.entries(names),{value:lang,fn:v=>{cfg.lang=v;save()},menu:true});
 b=section(root,T('While playing'));toggle(b,'minimize',T('Minimize Launcher While Playing'),T('The window comes back when the game closes.'),cfg.minimize!==false,v=>cfg.minimize=v);
 b=section(root,T('First-time setup'));btn(row(b,'again',T('First-time setup'),T('Changes save automatically')),T('Start'),()=>{stage=1;render()},'','again').disabled=game||!!busy
}

/* ---- Last session ---- */
const middle=a=>{const s=[...a].sort((x,y)=>x-y);return s[s.length>>1]};
function report(main){
 add(main,'h2','',T('Last session'));
 if(!session){add(main,'p','soft',T('Play a session to see how steady it was and what caused each hitch.'));return}
 const raw=session.fps;let v=raw;if(v.length>120){const n=v.length/120;v=Array.from({length:120},(_,i)=>Math.min(...raw.slice(Math.floor(i*n),Math.max(Math.floor(i*n)+1,Math.floor((i+1)*n)))))}if(v.length===1)v=[v[0],v[0]];
 const d=add(main,'dl','facts');for(const [k,t] of [[T('Rendered FPS'),Math.round(middle(raw))],[T('Lowest'),Math.round(Math.min(...raw))],[T('Highest'),Math.round(Math.max(...raw))],[T('Hitches'),session.hitches],...(session.free!=null?[[T('Lowest free memory'),iso((session.free/1024).toFixed(1)+' GB')]]:[])]){const x=add(d,'div');add(x,'dt','',k);add(add(x,'dd'),'bdi','',t)}
 const top=Math.max(36,...v)*1.1,X=i=>(i/(v.length-1)*1000).toFixed(1),Y=n=>(200-n/top*200).toFixed(1),line=v.map((n,i)=>(i?'L':'M')+X(i)+' '+Y(n)).join('');
 main.insertAdjacentHTML('beforeend',`<svg class="graph" viewBox="0 0 1000 200" preserveAspectRatio="none" role="img" aria-label="${esc(T('Rendered FPS'))}"><path d="M0 200H1000M0 ${Y(30)}H1000" stroke="var(--line)" vector-effect="non-scaling-stroke"/><path d="${line}L1000 200L0 200Z" fill="var(--ac)" opacity=".1"/><path d="${line}" fill="none" stroke="var(--ac)" stroke-width="2" vector-effect="non-scaling-stroke"/></svg>`);
 const s=add(main,'div','scale');s.dir='ltr';add(s,'span','','0:00');add(s,'span','',`${Math.floor(raw.length*5/60)}:${String(raw.length*5%60).padStart(2,'0')}`);
 if(session.hitches){const g=add(main,'div','causes');for(const [k,n] of [['lists',T('Waiting for draw commands')],['shaders',T('Preparing shaders')],['other',T('Other causes')]])if(session[k]){add(g,'span','',n);add(g,'i').style.setProperty('--n',session[k]/session.hitches*100+'%');add(g,'b','',session[k])}}
}

/* ---- System ---- */
function system(pane){({Health:health,Runtimes:runtimes,Tools:tools})[sub.System](pane)}
function health(p){
 const a=$('actions');btn(a,T('Open Logs Folder'),()=>post('logs'),'','logs');btn(a,T('Recheck all'),()=>post('rescan'),'','recheck').disabled=!!busy||game;
 const s=section(p),fact=(ok,label,text,b,fn)=>{const f=add(s,'div','line '+(ok?'ok':'bad'));add(f,'i').innerHTML=ok?icons.yes:icons.no;const x=add(f,'div');const nm=add(x,'strong','',label);if(label===T('Game folder'))star(nm);add(add(x,'small'),'bdi','',text);btn(f,b,fn)};
 fact(valid,T('Game folder'),cfg.folder||T('Not set'),T('Change'),()=>post('pick'));fact(!!cache.saved,T('Shaders'),cache.saved?T('Shaders ready'):T('Prepared on first play'),T('Show'),()=>go('Settings','Game'));
 const want=suited(),have=want.filter(i=>installed[i]).length;fact(have===want.length,T('Runtimes'),`${have}/${want.length}`,T('Show'),()=>go('System','Runtimes'));
 report(section(p));
 const h=section(p,T('System')),d=add(h,'dl','facts');for(const [k,v] of [[T('Graphics'),(pc.gpu||'').replace('NVIDIA GeForce ','')],['VRAM',pc.vram+' GB'],['RAM',pc.ram+' GB'],['CPU',(pc.cpu||'').replace(/\(R\)|\(TM\)|\d+th Gen |Intel |Core /g,'').trim()],[T('Display'),pc.hz>1?pc.hz+' Hz':T('Not reported')]]){const x=add(d,'div');add(x,'dt','',k);add(add(x,'dd'),'bdi','',v)}
}
function runtimes(p){
 const a=$('actions'),need=suited().filter(i=>!installed[i]);btn(a,T('Import file…'),()=>post('import'),'','import').disabled=!!busy||game;if(need.length)btn(a,T('Install recommended'),()=>installAll(need),'main','all').disabled=!!busy||game;
 add(p,'p','soft',T('Downloads the components your GPU and settings need, such as DLSS or FSR Frame Generation, before you play.'));if(note)add(p,'div','note',note).role='status';
 const want=suited();for(const [title,ids] of [[T('Recommended for your GPU'),want],[T('Other downloads'),Object.keys(libs).filter(i=>!want.includes(i)&&fits(i))]]){if(!ids.length)continue;const s=section(p,title);
  for(const id of ids){const r=add(s,'div','line'),i=add(r,'div'),what={int8:T('Speeds up DLSS on RTX 20 and 30 series cards.'),mfg:T('Enables DLSS frame generation on RTX 20, 30 and 40 series cards.'),streamline:T('DLSS frame generation and NVIDIA Reflex.').replace('NVIDIA ',''),dlss:T('DLSS upscaling for GeForce RTX.'),fsr:T('FSR upscaling and 2× frame generation.'),host:installed.host?'':T('Extract the whole Veyr archive again.')}[id];const nm=add(i,'strong','',libs[id]);if(required.includes(id))star(nm);if(what)add(i,'small','',what);
   if(installed[id])add(r,'span','done',T('Verified'));else if(id===busy){const m=add(i,'small');m.append(task?iso(task.file)+' '+iso(`${task.step}/${task.count}`):T('Starting…'));add(add(i,'div','track'),'i').style.width=(task?(task.step-.5)/task.count*100:4)+'%';btn(r,T('Cancel'),()=>{queue=[];post('cancel')},'','cancel')}else if(id!=='host')btn(r,T('Install'),()=>installAll([id]),'','i-'+id).disabled=!!busy||game}}
}
let analysis='',score='';
function tools(p){
 const file=(parent,label,accept,fn)=>{const l=add(parent,'label','btn');add(l,'span','',label);const i=add(l,'input');i.type='file';i.accept=accept;i.ariaLabel=label;i.onchange=()=>fn(i.files[0])};
 const box=section(p),line=(a,b)=>{const l=add(box,'div','line'),d=add(l,'div');add(d,'strong','',a);add(d,'small','',b);return l};
 file(line(T('Frame time analysis'),analysis||T('A CSV with a BaseFrameMs column and at least 120 samples.')),T('Choose file'),'.csv',readCsv);
 const c=line(T('Compare two pictures'),score||T('Two PNG shots of the same scene and size. Differences are shown 8 times stronger.'));let a,b;const run=()=>a&&b&&compare(a,b);file(c,'1',"image/png",f=>{a=f;run()});file(c,'2',"image/png",f=>{b=f;run()});
 const v=add(p,'canvas');v.id='compare';v.hidden=true
}
async function readCsv(f){
 try{if(!f||f.size>24e6)throw 0;const rows=(await f.text()).trim().split(/\r?\n/);if(rows.shift()!=='BaseFrameMs'||rows.length<120||rows.length>1e6)throw 0;const a=rows.map(Number);if(a.some(n=>!isFinite(n)||n<=0))throw 0;a.sort((x,y)=>x-y);analysis=`${(a.length*1000/a.reduce((x,y)=>x+y)).toFixed(1)} FPS, P99 ${a[Math.ceil(.99*a.length)-1].toFixed(1)} ms`}catch{analysis='';notify(T('Could not be read.'))}render()
}
// Windows adaptation of PengVIn scripts/compare-upscalers.py MAE and amplified map, GPL-3.0-or-later.
function metrics(a,b){
 let sum=0,sq=0;for(let i=0;i<a.length;i+=4){let d=0;for(let j=0;j<3;j++){const e=Math.abs(a[i+j]-b[i+j]);d+=e;sq+=e*e}sum+=d;const t=Math.min(1,d*8/765),k=t<.33?t/.33:t<.66?(t-.33)/.33:(t-.66)/.34;a[i]=255*(t<.33?0:t<.66?k:1);a[i+1]=255*(t<.66?0:k);a[i+2]=255*(t<.33?k:t<.66?1-k:0);a[i+3]=255}
 const n=a.length*.75;return {mae:sum/n,psnr:10*Math.log10(65025*n/sq)}
}
async function compare(a,b){
 try{const [one,two]=await Promise.all([a,b].map(f=>createImageBitmap(f))),{width:w,height:h}=one;if(w!==two.width||h!==two.height||w*h>1e7)throw 0;const c=document.createElement('canvas');c.width=w;c.height=h;const g=c.getContext('2d',{willReadFrequently:true}),px=im=>{g.clearRect(0,0,w,h);g.drawImage(im,0,0);im.close();return g.getImageData(0,0,w,h)},x=px(one),y=px(two),r=metrics(x.data,y.data);score=`MAE ${r.mae.toFixed(3)}, PSNR ${r.psnr.toFixed(2)} dB`;render();const v=$('compare');v.width=w;v.height=h;v.getContext('2d').putImageData(x,0,0);v.hidden=false}catch{notify(T('Could not be read.'))}
}

/* ---- Saves and mods ---- */
function saves(p){
 btn($('actions'),T('Open Folder'),()=>post('saves'),'','opensaves');
 let s=section(p,T('Current saves'));if(!catalog.slots.length)add(s,'p','soft',T('No story saves yet.'));for(const n of catalog.slots)add(add(add(s,'div','line'),'div'),'strong','',n.split('~')[0]).dir='ltr';
 s=section(p,T('Import from another install'));add(s,'p','soft',T('Only missing slots are copied. Your current saves stay as they are.'));
 for(const o of catalog.sources){const l=add(s,'div','line'),d=add(l,'div');add(d,'strong','',o.name);add(d,'small','',list(o.slots.map((n,i)=>[n.split('~')[0],o.titles?.[i]].filter(Boolean).join(' '))));if(o.available)btn(l,T('Import')+' '+iso(`(${o.available})`),()=>post('copySlots',{path:o.path})).disabled=game;else add(l,'span','done',T('Saved'))}
 if(!catalog.sources.length)add(s,'p','soft',T('No other saves found. Pick a folder to search another location.'));const a=add(s,'div','acts');btn(a,T('Choose folder'),()=>post('copySlots',{manual:true})).disabled=game;btn(a,T('Refresh'),()=>post('catalog'))
}
function mods(p){
 btn($('actions'),T('Open Folder'),()=>post('mods'),'','openmods');add(p,'p','soft',T('Only add mods you trust. Copy .dll or .asi files directly into the mods folder.'));
 toggle(section(p),'modson',T('Load mods with the game'),'',!cfg.disableMods,v=>cfg.disableMods=!v,{off:game});
 const s=section(p,T('Native mods'));if(!catalog.mods.length)add(s,'p','soft',T('No native mods found.'));for(const m of catalog.mods)add(add(add(s,'div','line'),'div'),'strong','',m).dir='ltr';
 btn(add(s,'div','acts'),T('Refresh'),()=>post('catalog'))
}

/* ---- Installing and first run ---- */
function installAll(ids){queue=ids.filter(i=>!installed[i]&&i!=='host');note='';failure='';next()}
function next(){busy=active=queue.shift()||'';task=null;if(busy)post('install',{id:busy});else if(stage===3&&required.every(k=>installed[k])&&!failure)return finish();render()}
let looking=false,sought=false,found=false;
function star(el){const s=add(el,'span','star',' *');s.title=T('Required');return el}
function detect(){if(looking)return;looking=true;failure='';Promise.resolve(post('detect')).finally(()=>{looking=false;found=valid;render()});if(sought&&stage===2&&$('next'))render()}
/** The three pages of the first run. The wall lists them, the bar below holds the way back and on. */
function wizard(pane){
 const names3=[T('Language'),T('Game folder'),T('Runtimes')],list=$('steps'),go=$('go'),p=add(pane,'div','wizard'),stuck=!!busy||looking;
 list.replaceChildren();list.ariaLabel=T('First-time setup');go.replaceChildren();
 names3.forEach((n,i)=>{const l=add(list,'li',i+1<stage?'past':i+1===stage?'now':'');if(i+1===stage)l.setAttribute('aria-current','step');const m=add(l,'i','',i+1<stage?'':i+1);if(i+1<stage)m.innerHTML=icons.yes;add(l,'span','',n)});
 const head=(t,d)=>{$('title').textContent=t;if(d)add(p,'p','soft',d)},tile=(root,t,fn)=>{const b=add(root,'button','tile');b.type='button';add(b,'span','',t);b.onclick=fn;return b};
 const legend=add(go,'p');if(stage>1){star(legend);legend.append(' '+T('Required'))}
 if(stage>1)tile(go,T('Back'),()=>{stage--;failure='';render()}).disabled=stuck;
 const onward=(t,ok,fn)=>{const n=tile(go,t,fn);n.classList.add('main');n.id='next';n.disabled=!ok},step=()=>{stage++;failure='';render()},trouble=()=>{if(failure)add(p,'div','note',failure).role='alert'};
 if(stage===1){
  head(T('Welcome to Veyr'),T('Pick your language to begin.'));const g=add(p,'div','tongues');
  for(const [id,n] of Object.entries(names)){const b=tile(g,n,()=>{cfg.lang=id;save()});b.lang=id;b.dataset.key='lang'+id;b.setAttribute('aria-pressed',String(id===lang))}
  onward(T('Next'),true,step)
 }
 if(stage===2){
  if(!valid&&!sought){sought=true;detect()}
  head(T('Game folder'));const box=add(p,'div','place '+(looking?'look':valid?'ok':'bad'));if(valid&&found&&!looking){found=false;box.classList.add('found')}
  const line=(name,path,label,fn)=>{const l=add(box,'div','line '+(looking?'':valid?'ok':'bad'));add(l,'i').innerHTML=looking?'':valid?icons.yes:icons.no;const d=add(l,'div');star(add(d,'strong','',name));add(add(d,'small'),'bdi','',looking?T('Detecting…'):valid?path:T('Not found'));btn(l,label,fn).disabled=looking};
  line(T('Game folder'),cfg.folder,T('Choose folder'),()=>post('pick'));line('game_scarlett_master.exe',cfg.folder+'\\game_scarlett_master.exe',T('Choose file'),()=>post('pick',{exe:true}));
  if(looking)add(box,'div','scan');trouble();btn(add(p,'div','acts'),looking?T('Detecting…'):T('Detect automatically'),detect).disabled=looking;onward(T('Next'),valid&&!looking,step)
 }
 if(stage===3){
  picked??=new Set(suited());head(T('Runtimes'),(pc.gpu||'').replace(/^(NVIDIA|AMD) (GeForce )?/,'')+(pc.vram?`, ${pc.vram} GB`:''));const box=add(p,'div','kit');
  for(const id of Object.keys(libs).filter(fits)){
   const at=id===busy,l=add(box,'label','line'+(at?' at':'')),c=add(l,'input');c.type='checkbox';const must=required.includes(id);c.checked=!!installed[id]||must||picked.has(id);c.disabled=must||!!installed[id]||!!busy;c.onchange=()=>{c.checked?picked.add(id):picked.delete(id);render()};
   const nm=add(add(l,'div'),'strong','',libs[id]);if(must)star(nm);add(l,'span',installed[id]?'done':'',installed[id]?T('Verified'):at?(task?`${task.step} / ${task.count}`:T('Installing…')):must?'':T('Optional'));
   if(at){const t=add(l,'div','track');add(t,'i').style.width=(task?100*task.step/task.count:4)+'%'}
  }
  trouble();const need=[...new Set([...required,...picked])].filter(i=>!installed[i]);
  if(busy)tile(go,T('Cancel'),()=>{queue=[];post('cancel')}).id='next';
  else{if(required.every(k=>installed[k])&&need.length)tile(go,T('Skip'),finish);onward(need.length?T('Install'):T('Finish setup'),installed.host,()=>need.length?installAll(need):finish())}
 }
}
function finish(){if(!valid||!required.every(k=>installed[k]))return;const first=!cfg.setup;cfg.setup=true;stage=0;busy=active='';if(first&&!cfg.custom&&cfg.preset!=='Custom')tune(true);else save()}

const errors={'Save import failed':()=>T('Could not copy the saves. Close the game in every launcher and try again.'),'No compatible saves':()=>T('No saves found in that folder. Choose another install or a backup folder.'),'Game files incomplete':()=>T('Game files are missing in that folder.'),'Cannot save profile':()=>T('Save failed'),Busy:()=>T('Another launcher operation is in progress'),'Another task is running':()=>T('Another launcher operation is in progress'),'Setup required':()=>T('Setup required'),Cancelled:()=>T('Operation canceled'),'Connection timed out':()=>T('Connection timed out.')};
const say=s=>s?(errors[s]?.()||s):'';
function receive(m){
 if(m.library)catalog=m.library;
 if(m.event==='catalog'){if(m.copied!=null)notify(T('Imported')+' '+iso(m.copied));render();return}
 if(m.event==='info'){
  const first=!ready1;ready1=true;({pc,installed,game,valid}=m);cache=m.shaderCache||{};previous=m.previous;session=m.session||null;cfg=m.settings||{};if(!game)frame=null;failure='';
  if(first&&(!cfg.setup||!valid||!required.every(k=>installed[k])))stage=!cfg.setup?1:!valid?2:3;
  const fresh=!cfg.resolution;render();if(fresh)tune(true);if(first){document.body.classList.remove('boot');slide();if(!stage)bar();shown='';at=-1;arrive();document.fonts.ready.then(()=>{slide();spots={};settle()})}return
 }
 if(m.event==='progress'){task=m;render()}
 if(m.event==='end'){installed=m.installed||installed;failure=say(m.error);if(m.imported!=null)note=T('Imported')+' '+iso(m.imported);else if(failure)note=failure;if(failure){queue=[];if(!stage)notify(failure)}if(busy)next();else render()}
 if(m.event==='error'){busy=active='';queue=[];failure=say(m.message);render();if(!stage)notify(failure)}
 if(m.event==='fps'){frame=m;bar()}
 if(m.event==='exit'){game=false;frame=null;if('session' in m)session=m.session;if(m.shaderCache)cache=m.shaderCache;render();if(m.code)notify(T('The game closed unexpectedly')+' '+iso(`(${m.code})`))}
}
addEventListener('resize',()=>{slide();settle()});
$('search').oninput=()=>{find=$('search').value;render();$('search').focus()};
addEventListener('keydown',e=>{if((e.ctrlKey&&(e.key==='k'||e.key==='f')||e.key==='/')&&!stage&&!/INPUT|SELECT/.test(document.activeElement.tagName)){e.preventDefault();if(tab!=='Settings')go('Settings');$('search').focus()}if(e.key==='Escape'&&find){find='';render()}});
post('info');
