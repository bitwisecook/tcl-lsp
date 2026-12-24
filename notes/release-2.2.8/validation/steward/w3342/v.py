import subprocess,sys,os
from concurrent.futures import ThreadPoolExecutor
os.chdir('/tmp/claude-0/s/297483460055/scratchpad/w3342/v')
S='/tmp/claude-0/s/297483460055/scratchpad/w71/tcl-'
LIVE={'switch':'switch [call p] { 1 { log local0. a } default { log local0. b } }','foreach':'foreach x [call p] { log local0. $x }','idx':'set a(0) x\n    log local0. $a([call p])','brq':'log local0. "{[call p]}"',
'stmt':'call p','if':'if {[call p]} { log local0. x }','elseif':'if {[HTTP::uri] eq "/"} { log local0. y } elseif {[call p]} { log local0. x }','while':'while {[call p] > 3} { break }','for':'for {set i [call p]} {$i<2} {incr i} { log local0. $i }','fornext':'for {set i 0} {$i<2} {incr i [call p]} { log local0. $i }',
'set':'set r [call p]; log local0. $r','target':'set b([call p]) 1; log local0. [array names b]','incr':'set n 1; incr n [call p]; log local0. $n','return':'return [call p]','expr':'set r [expr {[call p]+1}]; log local0. $r','exprq':'set r [expr "[call p]+1"]; log local0. $r','tern':'set r [expr {[HTTP::uri] eq "/" ? [call p] : 0}]; log local0. $r',
'nested':'log local0. [string length [string trim [call p]]]','catch':'catch { call p }','catchif':'if {[catch { call p } e]} { log local0. $e }','catchset':'set r [catch { call p }]; log local0. $r','swarm':'switch [HTTP::uri] { / { call p } }','swbr':'switch -glob [HTTP::uri] { "/a*" { log local0. [call p] } }','fbody':'foreach x {1 2} { log local0. [call p] }',
'after':'after 100 { call p }','eval':'eval { call p }','evalq':'eval "call p"','subst':'log local0. [subst {[call p]}]','evalb':'set r [eval { call p }]; log local0. $r','cmdhd':'HTTP::uri [call p]','multi':'set r "a[call p]b"; log local0. $r','lappend':'lappend l [call p]; log local0. $l','unset':'set b(1) 1; unset b([call p])','dollarb':'set {o p} 1; log local0. "${o p}[call p]"','ns':'call ::p','incrif':'if {[HTTP::uri] eq "/"} { if {"[call p]" eq "1"} { log local0. x } }','tableadd':'table set k [call p] 10','collect':'log local0. [lindex [list 1 [call p]] 1]'}
DEAD={'none':'log local0. x','braced':'log local0. {[call p]}','text':'log local0. "call p"','comment':'log local0. x\n    # call p','esc':'log local0. "\\[call p\\]"'}
def f(a):
    b,k,s=a;p=f'{b[:4]}{k}.tcl'
    open(p,'w').write('proc p {} { return 1 }\nwhen HTTP_REQUEST {\n    %s\n}\n'%s)
    r=subprocess.run([S+b,'opt','--dialect','f5-irules',p],capture_output=True,text=True)
    first=r.stdout.split('when HTTP_REQUEST')[0]
    return (b,k),('gone' if '# proc p' in first or 'proc p' not in first else 'kept')
B=sys.argv[1:]
with ThreadPoolExecutor(4) as e:R=dict(e.map(f,[(b,k,s) for b in B for k,s in {**LIVE,**DEAD}.items()]))
for n,g,w in (('live',LIVE,'kept'),('dead',DEAD,'gone')):
    for b in B:print(n,b,sum(R[b,k]==w for k in g),'of',len(g),'wrong:',[k for k in g if R[b,k]!=w])
