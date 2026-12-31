# iw.py BUILD...: W210 in iRules with `after` bodies and several `when`s. Truth is by construction: V = variable set on every path before use, U = never set.
import subprocess,sys,re,tempfile,itertools
from concurrent.futures import ThreadPoolExecutor
B='/tmp/steward-sets/bin/';D=tempfile.mkdtemp(prefix='steward-iw');P=[]
AF={'plain':'after 9 { %s }','per':'after 9 -periodic { %s }','catch':'catch {after 9 { %s }}','catchv':'catch {after 9 { %s }} err','id':'set id [after 9 { %s }]','if':'if {[info exists q]} { after 9 { %s } }','ifif':'if {1} { if {[HTTP::uri] eq "/"} { catch {after 9 { %s }} } }','nest':'after 9 { after 9 { %s } }','fe':'foreach i {1 2} { after 9 { %s } }'}
US={'log':'log local0. $%s','expr':'set zz [expr {$%s + 1}]','q':'log local0. "a $%s b"','if':'if {$%s} { log local0. x }'}
SET={'set':'set v 1','app':'append v a','la':'lassign {1 2} v w','re':'regexp {a} abc v','inc':'set v 0; incr v'}
def add(n,t,kind,l):P.append((n,t,kind,l))
for (a,A),(u,U) in itertools.product(AF.items(),US.items()):
    add(f'never.{a}.{u}','when HTTP_REQUEST {\n %s\n}\n'%(A%(U%'v')),'U',2)
    for s,S in SET.items():
        add(f'before.{s}.{a}.{u}','when HTTP_REQUEST {\n %s\n %s\n}\n'%(S,A%(U%'v')),'V',3)
        add(f'both.{s}.{a}.{u}','when HTTP_REQUEST {\n %s\n %s\n set v b\n}\n'%(S,A%(U%'v')),'V',3)
        add(f'other.{s}.{a}.{u}','when CLIENT_ACCEPTED {\n %s\n}\nwhen HTTP_REQUEST {\n %s\n}\n'%(S,A%(U%'v')),'V',5)
        add(f'after.{s}.{a}.{u}','when CLIENT_ACCEPTED {\n %s\n}\nwhen HTTP_REQUEST {\n log local0. hi\n}\nwhen HTTP_RESPONSE {\n %s\n}\n'%(A%(S),U%'v'),'V',8)
for i,(n,t,k,l) in enumerate(P):open(f'{D}/{i}.irul','w').write(t)
def do(a):
    b,i=a;r=subprocess.run([B+'tcl-'+b,'diag','--dialect','f5-irules',f'{D}/{i}.irul'],capture_output=True,text=True);o=r.stdout+r.stderr
    assert 'diagnostics=' in o or 'clean' in o.lower() or r.returncode==0,o[:300]
    return {int(m[1]) for m in re.finditer(r':(\d+):\d+: \w+ +W210[^\n]*',o)}
R={}
for b in sys.argv[1:]:
    with ThreadPoolExecutor(6) as e:R[b]=list(e.map(do,[(b,i) for i in range(len(P))]))
    f=[P[i][0] for i,x in enumerate(R[b]) if P[i][2]=='V' and x];t=sum(1 for i,x in enumerate(R[b]) if P[i][2]=='U' and x);n=sum(p[2]=='U' for p in P)
    print(b,len(P),'false',len(f),f[:6],'true',t,'of',n,'missed',[P[i][0] for i,x in enumerate(R[b]) if P[i][2]=='U' and not x][:6])
