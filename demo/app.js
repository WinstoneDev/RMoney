"use strict"
const q=s=>document.querySelector(s),box=q('article')
function row(text,value=''){
 const d=document.createElement('div'),b=document.createElement('b')
 d.className='line';d.textContent=text;b.textContent=value;d.append(b);box.append(d);return d
}
function removable(text,value,action){
 const button=document.createElement('button')
 button.textContent='×';button.setAttribute('aria-label','Retirer '+text)
 button.onclick=action;row(text,value).append(button)
}
let list=[['2026-03-01','Revenus',230000],['2026-03-03','Logement',-76000],['2026-03-04','Courses',-6940]]
const month=q('[type=month]');month.value='2026-03';month.onchange=draw
const euro=n=>(n/100).toLocaleString('fr',{style:'currency',currency:'EUR'})
function draw(){
 box.replaceChildren();let inc=0,out=0
 list.filter(x=>x[0].startsWith(month.value)).sort((a,b)=>a[0].localeCompare(b[0])).forEach(x=>{
 if(x[2]>0)inc+=x[2];else out-=x[2]
 removable(x[0]+' · '+x[1],euro(x[2]),()=>{list=list.filter(y=>y!==x);draw()})})
 q('h2').textContent=euro(inc-out)+' disponibles · '+euro(out)+' dépensés'
}
q('input').value='2026-03-05'
q('form').onsubmit=e=>{e.preventDefault();const [date,label,m]=[...e.target.elements].map(i=>i.value.trim())
 const p=/^([+-]?)(\d{1,8})(?:[,.](\d{1,2}))?$/.exec(m)
 if(!p||!label)return alert('Exemple de montant : -24,50')
 list.push([date,label,(p[1]==='-'?-1:1)*(Number(p[2])*100+Number((p[3]||'').padEnd(2,'0')))])
 month.value=date.slice(0,7);draw()};draw()
