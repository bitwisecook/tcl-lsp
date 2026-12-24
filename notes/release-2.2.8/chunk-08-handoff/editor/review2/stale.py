from c import *
import tempfile
root=Path('/tmp/claude-0/s/409314351984/scratchpad/review2/ws1'); root.mkdir(exist_ok=True)
A="namespace eval ::pkg { variable version 1 }\nputs $::pkg::version\n"
filler=''.join(f'proc f{i} {{x}} {{ set y [expr {{$x+{i}}}]; return $y }}\n' for i in range(400))
B0=filler+"puts hi\n"; B1=filler+"puts $::pkg::version\n"
(root/'a.tcl').write_text(A);(root/'b.tcl').write_text(B0)
a=(root/'a.tcl').as_uri();b=(root/'b.tcl').as_uri()
c=start(root)
try:
    c.wait_for_workspace_scan(120)
    openf(c,a,A);openf(c,b,B0);time.sleep(12)
    print('before edit',rename(c,a,1,14,'fresh'))
    change(c,b,B1,2)
    t=time.time();print('right after edit',rename(c,a,1,14,'fresh'),round(time.time()-t,2))
    time.sleep(12)
    print('settled',rename(c,a,1,14,'fresh'))
finally: c.shutdown()
