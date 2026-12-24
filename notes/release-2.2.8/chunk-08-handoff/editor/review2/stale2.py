from c import *
root=Path('/tmp/claude-0/s/409314351984/scratchpad/review2/ws5'); root.mkdir(exist_ok=True)
A="namespace eval ::pkg { variable version 1 }\nputs $::pkg::version\n"
B0="puts hi\n"; 
u=lambda n:(root/n).as_uri()
(root/'a.tcl').write_text(A);(root/'b.tcl').write_text(B0)
c=start(root)
try:
    openf(c,u('a.tcl'),A);openf(c,u('b.tcl'),B0);time.sleep(4)
    # tiny file: new reference, then rename at once
    change(c,u('b.tcl'),"puts $::pkg::version\n",2)
    print('ref added, immediate',rename(c,u('a.tcl'),1,14,'fresh'))
    time.sleep(3); print('settled',rename(c,u('a.tcl'),1,14,'fresh'))
    # collision gate: new declaration of the target then rename at once
    change(c,u('b.tcl'),"namespace eval ::pkg { variable fresh 2 }\nputs $::pkg::version\n",3)
    print('collision, immediate',rename(c,u('a.tcl'),1,14,'fresh'))
    time.sleep(3); print('collision, settled',rename(c,u('a.tcl'),1,14,'fresh'))
finally: c.shutdown()
