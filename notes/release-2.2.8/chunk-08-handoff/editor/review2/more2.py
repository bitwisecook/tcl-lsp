from c import *
import os
root=Path('/tmp/claude-0/s/409314351984/scratchpad/review2/ws2'); root.mkdir(exist_ok=True)
A="namespace eval ::pkg { variable version 1 }\nputs $::pkg::version\n"
R="puts $::pkg::version\n"
big=''.join(f'proc f{i} {{x}} {{ set y [expr {{$x+{i}}}]; return $y }}\n' for i in range(2500))
def u(n): return (root/n).as_uri()
# 2 cold + many docs + typing
(root/'a.tcl').write_text(A)
c=start(root)
try:
    openf(c,u('a.tcl'),A)
    for i in range(20): openf(c,u(f'm{i}.tcl'),R+big[:20000])
    t=time.time(); print('cold20',rename(c,u('a.tcl'),1,14,'fresh',110),round(time.time()-t,2))
    openf(c,u('big.tcl'),big)
    stop=[False];n=[1]
    def typ():
        while not stop[0]:
            n[0]+=1; change(c,u('big.tcl'),big+'set z '+'x'*(n[0]%50)+'\n',n[0]); time.sleep(0.03)
    th=threading.Thread(target=typ); th.start()
    for k in range(4):
        t=time.time(); r=rename(c,u('a.tcl'),1,14,'fresh',60); print('typing',str(r)[:80],round(time.time()-t,2)); time.sleep(0.5)
    stop[0]=True; th.join(); print('edits',n[0])
    t=time.time(); r=rename(c,u('a.tcl'),1,14,'fresh',60); print('after',str(r)[:80],round(time.time()-t,2))
except Exception as e: print(repr(e),c.process.poll(),'\n'.join(c.get_stderr_lines()[-30:]),c.get_log_messages()[-5:])
finally:
  try: c.shutdown()
  except Exception as e: print(repr(e))
