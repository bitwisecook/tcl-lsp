import os,subprocess,json,re,sys,collections,time,pickle
A='/home/user/w/base/target/ci/tcl';B=None
SW={'set':'set v a1','setcmd':'set v [clock seconds]','incr':'incr v 3','append':'append v x','lappend':'lappend v x',
'br':'if {[clock seconds] > 5} { set v a1 }','foreach':'foreach v {a b} { log local0. hi }','catch':'catch { set v a1 }','ncatch':'if {[catch {set v a1}]} { log local0. e }',
'regexp':'regexp {a(.)} [HTTP::host] m v','after':'after 10 { set v a1 }','switch':'switch [HTTP::host] { a { set v a1 } default { set v b1 } }','while':'while {[incr i] < 3} { set v $i }'}
AW={'elt':'set v(k) a1','arrset':'array set v {k a1}','eltdyn':'set v([HTTP::host]) a1'}
SR={'cmd':'pool $v','str':'log local0. "x $v"','setr':'log local0. [set v]','ie':'if {[info exists v]} { log local0. y }','nie':'if {![info exists v]} { log local0. y }',
'if':'if {$v eq "a1"} { log local0. y }','switch':'switch -- $v { a1 { log local0. y } }','while':'while {$v eq "a1"} { log local0. y; break }','foreach':'foreach q $v { log local0. $q }',
'catchs':'catch { pool $v }','ncatch':'if {[catch {pool $v}]} { log local0. y }','eval':'eval { log local0. $v }','evalq':'eval "log local0. \\$v"','evals':'eval [list log local0. $v]','after':'after 10 { log local0. $v }',
'upv':'call p v','sub':'log local0. [subst {$v}]','expr':'log local0. [expr {$v eq "a1"}]','expri':'log local0. [expr {[string length $v] > 1}]','ret':'return $v','respond':'HTTP::respond 200 content "<$v>"',
'class':'if {[class match $v equals dg]} { log local0. y }','table':'table set k $v','incr':'incr v; log local0. $v','appendr':'append v z; log local0. $v','alias':'upvar 0 v w; log local0. $w','dyn':'set n v; log local0. [set $n]','vars':'log local0. [info vars]',
'brace':'log local0. ${v}','condr':'if {[HTTP::host] eq "a"} { set v b }; log local0. $v','loopr':'foreach q {1 2} { if {$q == 2} { log local0. $v }; if {$q == 9} { set v c } }','ifcatch':'if {[HTTP::host] eq "a"} { catch { pool $v } }','deep':'if {[catch {if {[HTTP::host] eq "a"} { foreach q {1} { pool $v } }}]} { log local0. y }','afterid':'set id [after 10 { log local0. $v }]','aftproc':'after 10 { call q $v }','swbody':'switch [HTTP::host] { a { log local0. $v } }','iec':'if {[catch {info exists v} r]} { log local0. $r }','unsetr':'if {[catch {unset v}]} { log local0. missing }','elseif':'if {[HTTP::host] eq "a"} { log local0. z } elseif {$v eq "a1"} { log local0. y }','ltern':'log local0. [expr {[info exists v] ? 1 : 0}]'}
AR={'elt':'log local0. $v(k)','get':'log local0. [array get v]','names':'foreach q [array names v] { log local0. $q }','aex':'if {[array exists v]} { log local0. y }','iee':'if {[info exists v(k)]} { log local0. y }','size':'log local0. [array size v]','ncatch':'if {[catch {pool $v(k)}]} { log local0. y }','after':'after 10 { log local0. $v(k) }','upv':'call pa v','dyn':'log local0. $v([HTTP::host])','search':'if {[array size v] > 0} { log local0. y }'}
# (writer, reader, live)
P=[('CLIENT_ACCEPTED','HTTP_REQUEST',1),('HTTP_REQUEST','HTTP_RESPONSE',1),('HTTP_RESPONSE','HTTP_REQUEST',1),('HTTP_REQUEST','CLIENT_CLOSED',1),('HTTP_REQUEST','SERVER_CLOSED',1),
('CLIENT_ACCEPTED priority 100','CLIENT_ACCEPTED priority 200',1),('HTTP_REQUEST priority 100','HTTP_REQUEST priority 200',1),('HTTP_REQUEST priority 200','HTTP_REQUEST priority 100',1),
('CLIENT_ACCEPTED','CLIENTSSL_HANDSHAKE',1),('CLIENTSSL_CLIENTCERT','CLIENTSSL_HANDSHAKE',1),('CLIENTSSL_HANDSHAKE','HTTP_REQUEST',1),('HTTP_REQUEST','ACCESS_POLICY_COMPLETED',1),('HTTP_REQUEST','LB_FAILED',1),('CLIENT_ACCEPTED','CLIENT_DATA',1),('SERVER_CONNECTED','SERVER_DATA',1),('HTTP_REQUEST','HTTP_REQUEST_DATA',1),('CLIENT_ACCEPTED','WS_CLIENT_FRAME',1),('CLIENT_ACCEPTED','XYZ_EVENT',1),('XYZ_EVENT','CLIENT_CLOSED',1),
('HTTP_REQUEST','CLIENT_ACCEPTED',0),('CLIENT_CLOSED','HTTP_REQUEST',0),('CLIENT_ACCEPTED priority 200','CLIENT_ACCEPTED priority 100',0)]
SELF=['HTTP_REQUEST','CLIENT_ACCEPTED','CLIENT_DATA']
def cases(full):
    for W,R in((SW,SR),(AW,AR)):
        for w,wt in W.items():
            for r,rt in R.items():
                for a,b,l in P:
                    if not full and w not in('set','elt') and (a,b) not in(('CLIENT_ACCEPTED','HTTP_REQUEST'),('HTTP_RESPONSE','HTTP_REQUEST'),('HTTP_REQUEST','CLIENT_CLOSED')): continue
                    yield (w,r,a+'>'+b,l),f'when {a} {{\n    {wt}\n}}\nwhen {b} {{\n    {rt}\n}}\n'
                for e in SELF:
                    if not full and w not in('set','elt','incr') : continue
                    yield (w,r,'self '+e,int(e!='CLIENT_ACCEPTED')),f'when {e} {{\n    {rt}\n    {wt}\n}}\n'
PROC='proc p {n} { upvar 1 $n x; log local0. $x }\nproc pa {n} { upvar 1 $n x; log local0. $x(k) }\nproc q {x} { log local0. $x }\n'
def run(cs,tag,d):
    os.makedirs(d,exist_ok=True)
    res=[]
    for s in range(0,len(cs),400):
        ch=cs[s:s+400];fs=[]
        for i,(k,t) in enumerate(ch):
            f=f'{d}/{s+i:05}.irul';open(f,'w').write(f'# CASE {s+i}\n'+(PROC if 'call ' in t else '')+t);fs.append(f)
        for n,b in(('A',A),):
            o=subprocess.run([b,'opt','--dialect','irules']+fs,capture_output=True,text=True).stdout
            body,_,rep=o.partition('\n# -------------')
            outs={int(x.split('\n',1)[0]):x.split('\n',1)[1] for x in re.split(r'^# CASE ',body,flags=re.M)[1:]}
            codes=collections.defaultdict(list);cur=None
            for l in rep.splitlines():
                m=re.match(r'# file: .*/(\d+)\.irul',l)
                if m:cur=int(m[1])
                m=re.match(r'# (O\d+)',l)
                if m:codes[cur].append(m[1])
            j=subprocess.run([b,'diag','--dialect','irules','--json']+fs,capture_output=True,text=True).stdout
            j=j[:j.rfind(']')+1]
            dg={int(os.path.basename(x['file'])[:-5]):sorted(f"{y['code']}@{y['line']}" for y in x['diagnostics']) for x in json.loads(j)}
            for i in range(len(ch)):
                res.append((n,s+i,codes.get(s+i,[]),outs.get(s+i),dg.get(s+i,[])))
        pickle.dump((cs[:s+400],res),open(tag+'.pkl.t','wb'));os.replace(tag+'.pkl.t',tag+'.pkl')
        print(tag,s,time.time(),file=sys.stderr,flush=True)
    pickle.dump((cs,res),open(tag+'.pkl','wb'))
if __name__=='__main__':
    cs=list(cases(False));import random;random.seed(1);random.shuffle(cs);cs=cs[:int(sys.argv[1])];print(len(cs));run(cs,'m1','m1')
