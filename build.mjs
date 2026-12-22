// Builds dist/index.html. Node 22.13 or newer. The Rust build only needs dist/.
// Most translated terms are read from src/locales (VODKA 0.8.1, GPL-3.0-or-later).
import fs from 'node:fs';
import {stripTypeScriptTypes} from 'node:module';
const read=p=>fs.readFileSync(p,'utf8').replaceAll('\r\n','\n');
const i18n=read('src/i18n.ts'),app=read('ui/app.js'),own=JSON.parse(read('ui/strings.json'));
const locale=i18n.slice(i18n.indexOf('export function systemLocale'),i18n.indexOf('/** Keep the saved')).replace('export ','');
const keys=[...new Set([...app.matchAll(/\bT\('((?:[^'\\]|\\.)*)'/g)].map(m=>m[1].replaceAll("\\'","'")))].concat(['Low','Medium','High']);
const catalogs={},missing={};
for(const f of fs.readdirSync('src/locales').filter(f=>f.endsWith('.ts'))){
 const id=f.slice(0,-3),all={};
 for(const line of read('src/locales/'+f).split('\n')){if(!line.trim().startsWith('"'))continue;Object.assign(all,JSON.parse('{'+line.trim().replace(/,$/,'')+'}'))}
 const table=catalogs[id]={};
 for(const k of keys){const v=own[k]?.[id]??all[k];if(v)table[k]=v;else (missing[k]??=[]).push(id)}
}
if(process.argv.includes('--missing')){console.log(JSON.stringify(missing));process.exit()}
if(Object.keys(missing).length)throw Error('Untranslated: '+JSON.stringify(missing));
for(const [k,t] of Object.entries(own))for(const id in catalogs){if(!t[id])throw Error(id+' lacks '+k);for(const p of k.match(/\{\d\}/g)||[])if(!t[id].includes(p))throw Error(`${id} loses ${p} in ${k}`)}
const js='const catalogs='+JSON.stringify(catalogs).replaceAll('<','\\u003c')+';\n'+stripTypeScriptTypes(locale)+'\n'+app;
new Function(js);
for(const marker of ['function sendMessage(','function languageMenu('])if(js.split(marker).length!==2)throw Error('portable/src/main.rs needs exactly one '+marker);
const css=read('ui/veyr.css').replace(/@@([\w-]+)@@/g,(_,f)=>fs.readFileSync(`ui/fonts/${f}.woff`).toString('base64'));
fs.mkdirSync('dist',{recursive:true});
fs.writeFileSync('dist/index.html',read('ui/template.html').replace('/*ICON*/',()=>fs.readFileSync('brand/favicon.png').toString('base64')).replace('/*STYLE*/',()=>css).replace('/*SCRIPT*/',()=>js));
console.log('dist/index.html',fs.statSync('dist/index.html').size,'bytes,',keys.length,'terms in',Object.keys(catalogs).length+1,'languages');
