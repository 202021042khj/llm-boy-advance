// Float reference forward pass (llama2.c run.c semantics), greedy decode.
// Usage: node tools/tinyllm/ref.js [steps] [prompt]  -> prints token ids then text.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
const D = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', 'downloads', 'tinyllm');
const steps = +(process.argv[2] || 100);
const prompt = process.argv[3] || '';
const b = fs.readFileSync(path.join(D, 'stories260K.bin'));
const [dim, hid, L, H, KH, V, S] = [0,1,2,3,4,5,6].map(i => b.readInt32LE(i*4));
const f = new Float32Array(b.buffer.slice(b.byteOffset+28, b.byteOffset+b.length));
let o = 0; const t = n => { const a = f.subarray(o, o+n); o += n; return a; };
const hs = dim/H, kvd = KH*hs;
const emb=t(V*dim), ra=t(L*dim), wq=t(L*dim*dim), wk=t(L*dim*kvd), wv=t(L*dim*kvd), wo=t(L*dim*dim),
  rf=t(L*dim), w1=t(L*dim*hid), w2=t(L*hid*dim), w3=t(L*dim*hid), rfin=t(dim);
const tb = fs.readFileSync(path.join(D, 'tok512.bin')); let p = 4; const voc=[], sc=[];
for (let i=0;i<V;i++){ sc.push(tb.readFloatLE(p)); p+=4; const n=tb.readInt32LE(p); p+=4; voc.push(tb.subarray(p,p+n).toString('latin1')); p+=n; }
const rms=(x,w,wo_)=>{let s=0;for(const v of x)s+=v*v;s=1/Math.sqrt(s/x.length+1e-5);return x.map((v,i)=>v*s*w[wo_+i]);};
const mm=(x,w,wo_,n,d)=>{const r=new Float64Array(d);for(let i=0;i<d;i++){let a=0;for(let j=0;j<n;j++)a+=w[wo_+i*n+j]*x[j];r[i]=a;}return r;};
const kc=[],vc=[]; for(let l=0;l<L;l++){kc.push([]);vc.push([]);}
const ropeF=(v,pos)=>{for(let i=0;i<v.length;i+=2){const hd=i%hs,fr=1/Math.pow(10000,hd/hs),a=pos*fr,c=Math.cos(a),s=Math.sin(a),x0=v[i],x1=v[i+1];v[i]=x0*c-x1*s;v[i+1]=x0*s+x1*c;}};
function fwd(tok,pos){let x=Float64Array.from(emb.subarray(tok*dim,(tok+1)*dim));
 for(let l=0;l<L;l++){let xb=rms(x,ra,l*dim);const q=mm(xb,wq,l*dim*dim,dim,dim),k=mm(xb,wk,l*dim*kvd,dim,kvd),v=mm(xb,wv,l*dim*kvd,dim,kvd);
  ropeF(q,pos);ropeF(k,pos);kc[l][pos]=k;vc[l][pos]=v;const out=new Float64Array(dim);
  for(let h=0;h<H;h++){const ko=Math.floor(h/(H/KH))*hs;const a=[];for(let s=0;s<=pos;s++){let d=0;for(let i=0;i<hs;i++)d+=q[h*hs+i]*kc[l][s][ko+i];a.push(d/Math.sqrt(hs));}
   const m=Math.max(...a);let su=0;for(let s=0;s<=pos;s++){a[s]=Math.exp(a[s]-m);su+=a[s];}
   for(let s=0;s<=pos;s++)for(let i=0;i<hs;i++)out[h*hs+i]+=a[s]/su*vc[l][s][ko+i];}
  const o2=mm(out,wo,l*dim*dim,dim,dim);for(let i=0;i<dim;i++)x[i]+=o2[i];
  xb=rms(x,rf,l*dim);const h1=mm(xb,w1,l*dim*hid,dim,hid),h3=mm(xb,w3,l*dim*hid,dim,hid);
  for(let i=0;i<hid;i++){const v_=h1[i];h1[i]=v_/(1+Math.exp(-v_))*h3[i];}
  const o3=mm(h1,w2,l*hid*dim,hid,dim);for(let i=0;i<dim;i++)x[i]+=o3[i];}
 x=rms(x,rfin,0);return mm(x,emb,0,dim,V);}
// encode
const find=s=>voc.indexOf(s);
let toks=[];
if(prompt){toks=[find(' ')];for(const c of prompt){const i=find(c);toks.push(i>=0?i:c.charCodeAt(0)+3);}
 for(;;){let best=-1e10,bi=-1,bt=-1;for(let i=0;i+1<toks.length;i++){const id=find(voc[toks[i]]+voc[toks[i+1]]);if(id>=0&&sc[id]>best){best=sc[id];bi=i;bt=id;}}
  if(bi<0)break;toks.splice(bi,2,bt);}}
toks=[1,...toks];
const ids=[];let tok=1,pos=0,ti=0;let text='';
for(;pos<steps;pos++){ if(ti<toks.length)tok=toks[ti++]; const lg=fwd(tok,pos); if(ti<toks.length)continue;
 let nx=0;for(let i=1;i<V;i++)if(lg[i]>lg[nx])nx=i; if(nx===1||nx===2)break; ids.push(nx);
 let piece=voc[nx]; if(tok===1&&piece[0]===' ')piece=piece.slice(1); text+=piece; tok=nx;}
console.log(ids.join(' ')); console.log(text);
