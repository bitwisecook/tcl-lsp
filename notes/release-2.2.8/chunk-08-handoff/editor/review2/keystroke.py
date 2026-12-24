from c import *
root=Path('/tmp/claude-0/s/409314351984/scratchpad/review2/ws4'); root.mkdir(exist_ok=True)
A="namespace eval ::pkg { variable version 1 }\nputs $::pkg::version\n"
body=''.join(f'proc g{i} {{x}} {{ set y [expr {{$x+{i}}}]; return $y }}\n' for i in range(60))
u=lambda n:(root/n).as_uri()
(root/'a.tcl').write_text(A)
c=start(root)
def wd():
    while c.process.poll() is None:
        try:
            r=int(next(l for l in open(f'/proc/{c.process.pid}/status') if l.startswith('VmRSS')).split()[1])//1024
            if r>1500: print('KILL own'); c.process.kill()
        except Exception: return
        time.sleep(0.2)
threading.Thread(target=wd,daemon=True).start()
try:
    openf(c,u('a.tcl'),A); openf(c,u('big.tcl'),body); time.sleep(6)
    t=time.time(); print('idle',rename(c,u('a.tcl'),1,14,'fresh'),round(time.time()-t,2))
    stop=[False];n=[1]
    def typ():
        while not stop[0]:
            n[0]+=1; change(c,u('big.tcl'),body+'set z '+'x'*(n[0]%50)+'\n',n[0]); time.sleep(0.05)
    th=threading.Thread(target=typ); th.start()
    for k in range(6):
        t=time.time(); r=rename(c,u('a.tcl'),1,14,'fresh',30); print('typing',str(r)[:80],round(time.time()-t,2),flush=True); time.sleep(0.4)
    stop[0]=True; th.join(); print('edits',n[0])
finally:
    try: c.shutdown()
    except Exception as e: print(repr(e)); c.process.kill()
