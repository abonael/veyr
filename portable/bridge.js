const key=location.hash.slice(1);
let chain=Promise.resolve();
const wait=ms=>new Promise(r=>setTimeout(r,ms));
const send=(m,more)=>fetch('/dispatch',{method:'POST',headers:{'Content-Type':'application/json','X-Veyr':key},body:JSON.stringify(m),cache:'no-store',...more});
/** A dropped request is tried again. When Veyr.exe is really gone, so is this window. */
async function deliver(m){
 for(let i=0;;i++){
  let r;try{r=await send(m)}catch{if(i>9){window.close();return}await wait(300);continue}
  if(!r.ok)return receive({event:'error',message:'Connection timed out'});
  const reply=await r.json();if(reply)receive(reply);return
 }
}
function sendMessage(op,data={}){const job=()=>deliver({op,...data}).catch(e=>console.error(e));chain=chain.then(job);return chain}
setInterval(()=>{if(!pending&&(busy||active||game&&!document.hidden)){pending=true;sendMessage('poll').finally(()=>pending=false)}},700);
addEventListener('pagehide',()=>send({op:'closed'},{keepalive:true}).catch(()=>{}));
