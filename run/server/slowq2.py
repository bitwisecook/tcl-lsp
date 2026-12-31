# while a slow rename runs: are hover and an edit's diagnostics answered?
import sys,os,time,threading
sys.argv,A=[sys.argv[0],sys.argv[1],'0'],sys.argv
exec(open('/tmp/steward-t0.py').read().split('random.seed')[0])
def cpu(p):
    f=open(f'/proc/{p}/stat').read().rsplit(')',1)[1].split();return (int(f[11])+int(f[12]))/100
b=A[2];q,n=A[3].split(':');s=lsp.S(b,D);p=s.p.pid;s.open(q,T[q]);h='counter/counter.tcl';s.open(h,T[h])
c=cpu(p);k=0
while k<4:time.sleep(1);d=cpu(p);k=k+1 if d-c<.05 else 0;c=d
at=next(a for (g,a,m) in S if g==q and m==n);R=[]
def go():
    t0=time.time();c0=cpu(p);e=s.rq('textDocument/rename',{'textDocument':{'uri':s.u(q)},'position':lsp.pos(T[q],at),'newName':n+'Zq'},900);R.append((round(time.time()-t0),round(cpu(p)-c0),str(e)[:160]))
E=len(A)>4 and A[4]=='edit';LIM=int(A[5]) if len(A)>5 else 400
th=threading.Thread(target=go,daemon=True);T0=time.time();th.start();time.sleep(1);i=0;L=[]
def ev(k,a):
    if a>1:print(' ',b,k,'at',round(time.time()-T0-a),'took',round(a,1),flush=True)
    L.append((k,a))
while th.is_alive() and time.time()-T0<LIM:
    i+=1;t0=time.time();e=s.rq('textDocument/hover',{'textDocument':{'uri':s.u(h)},'position':{'line':60,'character':3}},60);ev('hover',time.time()-t0)
    if E:
        t0=time.time();s.change(h,T[h]+'\n#'+str(i));s.settle(h,60);ev('diag',time.time()-t0)
    time.sleep(1)
print(b,n,'edit' if E else 'still','rename',R or 'running at %d'%(time.time()-T0),'cpu',round(cpu(p)),'asked',i,{k:round(max(a for q,a in L if q==k),1) for k in {q for q,a in L}},'threads',len(os.listdir(f'/proc/{p}/task')),flush=True);s.p.kill()
