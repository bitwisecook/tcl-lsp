import subprocess,sys,json
from concurrent.futures import ThreadPoolExecutor
import os;os.chdir('/tmp/claude-0/s/297483460055/scratchpad/w3298/v')
S='/tmp/claude-0/s/297483460055/scratchpad/w71/tcl-'
T='when CLIENT_ACCEPTED {\n    set mode "a1"\n}\nwhen HTTP_REQUEST {\n    %s\n}\n'
READ={'match':'if {[string match "a*" $mode]} { log local0. one }','while':'while {$mode < 3} { incr mode }','for':'for {} {$mode<3} {incr mode} { log local0. x }',
'class':'if {[class match $mode equals dg]} { log local0. x }','call':'if {[call pp $mode]} { log local0. x }','hdr':'if {[HTTP::header value $mode] eq ""} { log local0. x }','llen':'if {[llength $mode] > 1} { log local0. x }','slen':'if {[string length $mode] > 1} { log local0. x }',
'expr':'if {[expr {$mode?1:0}]} { log local0. x }','dict':'if {[dict exists $mode k]} { log local0. x }','switch':'switch -- [string tolower $mode] { a { log local0. x } }','quoted':'if {"$mode" eq "1"} { log local0. x }','unbr':'if "$mode == 1" { log local0. x }','elem':'if {$mode(a) eq "1"} { log local0. x }',
'elseif':'if {[HTTP::uri] eq "/"} { log local0. y } elseif {[string match a $mode]} { log local0. x }','nest':'if {[HTTP::uri] eq "/"} { if {$mode eq "a"} { log local0. x } }','ternary':'set r [expr {[HTTP::uri] eq "/" ? $mode : 0}]; log local0. $r','foreach':'foreach m $mode { log local0. $m }','catch':'if {[catch {log local0. $mode}]} { log local0. x }','stmt':'log local0. "mode=$mode"','rmw':'append mode b; log local0. $mode','swbr':'switch $mode { a1 { log local0. x } default { log local0. y } }','ret':'return $mode','loopwr':'while {[incr n] < 3} { log local0. $mode; set mode b }'}
CTRL={'unused':'log local0. x','literal':'log local0. {$mode}','retbr':'return {$mode}','overwr':'set mode b; log local0. $mode'}
def f(a):
    b,k,s,el=a; p=f'{b[:4]}{k}.tcl'
    src=(T%s) if not el else (T%s).replace('set mode "a1"','set mode(a) 1')
    open(p,'w').write(src)
    o=subprocess.run([S+b,'opt','--dialect','f5-irules',p],capture_output=True,text=True).stdout.split('\n\n\n# ---')[0]
    d=subprocess.run([S+b,'diag','--dialect','f5-irules',p],capture_output=True,text=True); d=d.stdout+d.stderr
    keep='set mode' in o.split('HTTP_REQUEST')[0]
    return b,k,keep,[c for c in ('W210','W220','W211','IRULE4005') if c in d]
B=['69c12becb','f93ef5f4b']
with ThreadPoolExecutor(4) as e:R={(b,k):(x,d) for b,k,x,d in e.map(f,[(b,k,s,k=='elem') for b in B for k,s in {**READ,**CTRL}.items()])}
for n in list(READ)+list(CTRL):print(('ctrl ' if n in CTRL else 'read ')+f'{n:8}',' | '.join(f'{"kept" if R[b,n][0] else "GONE"} {",".join(R[b,n][1])}' for b in B))
