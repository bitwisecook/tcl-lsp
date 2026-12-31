# ren.py DIR BUILD file:name OUT : one rename, whole answer to OUT, with time, peak memory and slowest hover in another file
import sys,os,time,json,threading
sys.argv,A=[sys.argv[0],sys.argv[1],'0'],sys.argv
exec(open('/tmp/steward-t0.py').read().split('random.seed')[0])
def cpu(p):
    f=open(f'/proc/{p}/stat').read().rsplit(')',1)[1].split();return (int(f[11])+int(f[12]))/100
def hwm(p):return round(int([l for l in open(f'/proc/{p}/status') if l.startswith('VmHWM')][0].split()[1])/1e6,1)
b=A[2];q,n=A[3].rsplit(':',1);s=lsp.S(b,D);p=s.p.pid;s.open(q,T[q]);h='counter/counter.tcl' if 'counter/counter.tcl' in T else q;s.open(h,T[h]);c=cpu(p);k=0
while k<4:time.sleep(1);d=cpu(p);k=k+1 if d-c<.05 else 0;c=d
at=next(a for (g,a,m) in S if g==q and m==n);R=[]
def go():
    t0=time.time();R.append(s.rq('textDocument/rename',{'textDocument':{'uri':s.u(q)},'position':lsp.pos(T[q],at),'newName':n+'Zq'},900));R.append(round(time.time()-t0,1))
m0=hwm(p);th=threading.Thread(target=go,daemon=True);th.start();w=[0]
while th.is_alive():
    t0=time.time();s.rq('textDocument/hover',{'textDocument':{'uri':s.u(h)},'position':{'line':60,'character':3}},300);w.append(time.time()-t0);time.sleep(.5)
e=R[0];json.dump(e,open(A[4],'w'));print(b,A[3],R[1],'s, peak GB',m0,hwm(p),'slowest hover',round(max(w),1),str(e.get('error','')) if isinstance(e,dict) and 'error' in e else {u.split('modules/')[-1]:len(x) for u,x in ((e or {}).get('changes') or {}).items()},flush=True);s.p.kill()
