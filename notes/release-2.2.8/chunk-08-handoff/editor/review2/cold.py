from c import *
import sys
N=int(sys.argv[1]);SZ=int(sys.argv[2]);REF=int(sys.argv[3])
root=Path('/tmp/claude-0/s/409314351984/scratchpad/review2/ws3'); root.mkdir(exist_ok=True)
A="namespace eval ::pkg { variable version 1 }\nputs $::pkg::version\n"
R="puts $::pkg::version\n" if REF else "puts hi\n"
body=''.join(f'proc f{i} {{x}} {{ set y [expr {{$x+{i}}}]; return $y }}\n' for i in range(SZ))
u=lambda n:(root/n).as_uri()
(root/'a.tcl').write_text(A)
c=start(root)
def rss():
    return int(next(l for l in open(f'/proc/{c.process.pid}/status') if l.startswith('VmRSS')).split()[1])//1024
def wd():
    while c.process.poll() is None:
        try:
            if rss()>2000: print('KILL own server at 2GB'); c.process.kill()
        except Exception: return
        time.sleep(0.3)
threading.Thread(target=wd,daemon=True).start()
t0=time.time()
try:
    openf(c,u('a.tcl'),A)
    for i in range(N): openf(c,u(f'm{i}.tcl'),R+body)
    res={}
    def go(k,f):
        t=time.time()
        try: r=f()
        except Exception as e: r=repr(e)
        res[k]=1; print(k,str(r)[:200],round(time.time()-t,2),flush=True)
    ths=[threading.Thread(target=go,args=('rename',lambda:rename(c,u('a.tcl'),1,14,'fresh',50)))]
    for n in ['a.tcl']+[f'm{i}.tcl' for i in range(N)][-2:]:
        ths.append(threading.Thread(target=go,args=('hover '+n,lambda n=n:c.send_request('textDocument/hover',{'textDocument':{'uri':u(n)},'position':{'line':0,'character':1}},timeout=50) is not None)))
    for t in ths: t.start(); time.sleep(0.01)
    for t in ths: t.join()
    print('rss',rss(),'elapsed',round(time.time()-t0,1))
    print('\n'.join(m[:200] for m in c.get_log_messages() if 'stall' in m or 'scan' in m or 'WARN' in m))
    print('deep',sum('deep diag' in m for m in c.get_log_messages()))
finally:
    try: c.shutdown()
    except Exception as e: print(repr(e)); c.process.kill()
