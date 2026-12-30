# wcache/p.py NAME...: scripts run again and again from a variable; the text stays, its meaning changes. Compared with tclsh 8.4-9.1.
import subprocess,os,sys,itertools
from concurrent.futures import ThreadPoolExecutor
S=os.path.expanduser('~/src/tcl-lsp-steward/bin/')
RUN={'if':'if 1 $x','eval':'eval $x','while':'set w 0; while {[incr w] < 2} $x','for':'for {set w 0} {$w < 1} {incr w} $x','foreach':'foreach w 1 $x','catch':'catch $x r; append log <$r>','upl':'uplevel 1 $x','upl0':'uplevel #0 $x','ns':'namespace eval ::q $x','sw':'switch a a $x','catif':'catch {if 1 $x} r; append log <$r>','ev2':'eval [list if 1 $x]','subst':'append log [subst "\\[$x\\]"]'}
BODY={'cmd':'c 1; c 2; append ::log [c 3]','set':'set v 1; incr v; append ::log $v','bad':'append ::log a; c 1; append ::log "b','brace':'append ::log a; c 2; append ::log {b','selfren':'c 1; catch {rename c c0; proc c a {append ::log R$a}}; c 2','selfdel':'c 1; catch {rename c {}}; catch {c 2} m; append ::log $m','nest':'if 1 {c 1; if 1 {c 2}}','ret':'c 1; if {$::k > 1} {error stop$::k}; c 2','loc':'append ::log [info exists loc]; set loc 1; append ::log [info level]','arr':'set a(k) $::k; append ::log $a(k)[array size a]','unk':'nosuch 1; c 2'}
CH={'none':'','redef':'proc c a {append ::log N$a}','ren':'catch {rename c old}; proc c a {append ::log M$a}','alias':'catch {rename c {}}; interp alias {} c {} append ::log A','nsc':'namespace eval ::q {proc c a {append ::log Q$a}}','builtin':'catch {rename set set0; proc set args {if {[string equal [lindex $args 0] v]} {append ::log S}; uplevel 1 [linsert $args 0 set0]}}','if':'catch {rename append ap0; proc append {n args} {uplevel 1 [linsert $args 0 ap0 $n]}}','unknown':'proc unknown args {append ::log U[lindex $args 0]}','many':'for {set z 0} {$z < 5000} {incr z} {if 1 "set zz $z"; eval "set zz $z"}','trace':'catch {trace variable ::log w {tr}}; proc tr args {}'}
P={}
for (r,rt),(b,bt),(c,ct) in itertools.product(RUN.items(),BODY.items(),CH.items()):
    if c=='many' and (len(P)%3): P[f'{r}.{b}.{c}']=None;continue
    P[f'{r}.{b}.{c}']='set log {}\nproc c a {append ::log C$a}\nnamespace eval ::q {}\nset k 0\nproc go {x} {set log {}; '+rt+'; append ::log ($log)}\nset x {'+bt.replace('{b','\\{b')+'}\n'*1 if b!='brace' else None
    if b=='brace':P[f'{r}.{b}.{c}']='set log {}\nproc c a {append ::log C$a}\nnamespace eval ::q {}\nset k 0\nproc go {x} {set log {}; '+rt+'; append ::log ($log)}\nset x "append ::log a; c 2; append ::log \\{b"\n'
    P[f'{r}.{b}.{c}']+='foreach k {1 2 3} {if {[catch {go $x} m]} {append log E:$m}; append log |; if {$k == 2} {'+ct+'}}\nputs $log\ncatch {puts [string length $errorInfo]:$errorInfo}\n'
P={k:v for k,v in P.items() if v}
def run(c,p):
    try:r=subprocess.run(c+[p],capture_output=True,text=True,timeout=20);return r.stdout.split('\n')[0],r.returncode,r.stdout
    except subprocess.TimeoutExpired:return 'timeout',9,''
if __name__=='__main__':
    os.makedirs('t',exist_ok=True)
    for k,v in P.items():open(f't/{k}.tcl','w').write(v)
    for V in ('8.4','8.5','8.6','9.0','9.1'):
        with ThreadPoolExecutor(int(os.environ.get('J','8'))) as e:
            W=list(e.map(lambda k:run([S+'tclsh'+V],f't/{k}.tcl'),P));R={}
            for b in sys.argv[1:]:
                R[b]=[k for k,w,g in zip(P,W,e.map(lambda k:run([S+'tclvm-'+b,'--tcl-version',V],f't/{k}.tcl'),P)) if g[:2]!=w[:2]]
                print(V,b,len(P),'wrong',len(R[b]),R[b][:8],flush=True)
            if len(sys.argv)>2:print('   only in',sys.argv[1],sorted(set(R[sys.argv[1]])-set(R[sys.argv[2]]))[:20],'| only in',sys.argv[2],len(set(R[sys.argv[2]])-set(R[sys.argv[1]])))
