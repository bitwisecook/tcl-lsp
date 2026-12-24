import subprocess,sys
from concurrent.futures import ThreadPoolExecutor
S='/tmp/claude-0/s/297483460055/scratchpad/w71/tcl-'
P={}
W=lambda e,b:'when %s {\n    %s\n}\n'%(e,b.replace('\n','\n    '))
RD={'catpool':'if {[catch {pool $mode}]} { reject }','caterr':'if {[catch {HTTP::header insert X $mode} err]} { log local0. $err }','catlen':'if {[catch {string length $mode} n]} { log local0. bad } else { log local0. $n }','after':'after 100 { log local0. $mode }','after2':'after 100 [list log local0. $mode]','evalset':'set r [eval {set mode}]; log local0. $r','evalq':'set r [eval "set mode"]; log local0. $r',
'catstmt':'catch {log local0. $mode}','catset':'set r [catch {log local0. $mode}]; log local0. $r','subst':'log local0. [subst {$mode}]','wcatch':'set i 0; while {[catch {pool $mode}] == 0 && $i < 2} { incr i }','elif':'if {0} { drop } elseif {[catch {pool $mode}]} { reject }','not':'if {![catch {pool $mode}]} { log local0. ok }','nestc':'if {[catch {catch {pool $mode} z; log local0. $z}]} { reject }','catif':'if {[catch {if {$mode eq "a1"} { pool p } else { pool q }}]} { reject }','swcat':'switch [catch {pool $mode}] { 0 { log local0. ok } default { reject } }','retcat':'log local0. [catch {pool $mode}]','afterif':'after 100 { if {$mode eq "a1"} { log local0. hit } else { log local0. miss } }','andc':'if {[HTTP::uri] ne "" && [catch {pool $mode}]} { reject }','setm':'if {[catch {set mode}]} { reject } else { log local0. ok }','infoe':'if {[catch {info exists mode} r] || !$r} { reject } else { pool p }','forc':'foreach a {1 2} { if {[catch {pool $mode$a}]} { reject } }','expc':'set z [expr {[catch {pool $mode}] ? "n" : "y"}]; log local0. $z'}
WR={'lit':'set mode "a1"','call':'set mode [IP::client_addr]','cond':'if {[IP::client_addr] ne ""} { set mode "a1" } else { set mode "b1" }','app':'append mode a1','two':'set mode "x"; log local0. $mode; set mode "a1"'}
for r,x in RD.items():
  for w,y in WR.items():
    P[f'A.{r}.{w}.ca-req']=W('CLIENT_ACCEPTED',y)+W('HTTP_REQUEST',x)
    P[f'A.{r}.{w}.req-resp']=W('HTTP_REQUEST',y)+W('HTTP_RESPONSE',x)
  P[f'A.{r}.lit.ca-close']=W('CLIENT_ACCEPTED',WR['lit'])+W('CLIENT_CLOSED',x)
  P[f'A.{r}.lit.same']=W('HTTP_REQUEST',WR['lit']+'\n'+x)
# kept for the next request on the connection
RN={'ie':'if {[info exists v]} { pool a }','ienot':'if {![info exists v]} { log local0. first } else { log local0. $v }','cat':'if {[catch {pool $v}]} { log local0. none }','ieval':'if {[info exists v] && $v eq "1"} { pool a }','catv':'catch {log local0. $v}','lenc':'if {[catch {string length $v} n]} { log local0. bad } else { log local0. $n }'}
WN={'one':'set v 1','call':'set v [HTTP::uri]','if':'if {[HTTP::uri] ne "/u1"} { set v 1 }','un':'if {[HTTP::uri] eq "/u1"} { unset v } else { set v 1 }','inc':'if {[info exists v]} { incr v } else { set v 1 }','arr':'set v 1; set w(k) 1'}
for r,x in RN.items():
  for w,y in WN.items():
    P[f'B.{r}.{w}.req']=W('HTTP_REQUEST',x+'\n'+y)
    for e in('HTTP_RESPONSE','LB_SELECTED','SERVER_CONNECTED','HTTP_REQUEST_SEND','HTTP_REQUEST_DATA'):
      P[f'B.{r}.{w}.{e}']=W('HTTP_REQUEST',x)+W(e,y)
    P[f'B.{r}.{w}.order']=W('HTTP_RESPONSE',y)+W('HTTP_REQUEST',x)
    P[f'B.{r}.{w}.resp2lb']=W('HTTP_REQUEST','log local0. r')+W('LB_SELECTED',x)+W('HTTP_RESPONSE',y)
# stores that stay dead, for over-blocking
DEAD={'unused':W('CLIENT_ACCEPTED','set mode "a1"')+W('HTTP_REQUEST','log local0. x'),'ow':W('HTTP_REQUEST','set mode "a1"\nset mode "b1"\nlog local0. $mode'),'owreq':W('HTTP_REQUEST','set v 1\nlog local0. $v')+W('HTTP_RESPONSE','set v 2'),'braced':W('CLIENT_ACCEPTED','set mode "a1"')+W('HTTP_REQUEST','log local0. {$mode}'),'unread':W('HTTP_REQUEST','log local0. x\nset v 1')}
def run(f):
    r=subprocess.run(['tclsh8.6','h.tcl',f],capture_output=True,text=True,timeout=20);return (r.stdout+r.stderr).strip()
def f(a):
    n,k,s,b=a;p=f't/{b}-{n}.tcl';open(p,'w').write(s)
    want=run(p);res=[]
    for prof in ('standard','full'):
        o=subprocess.run([S+b,'opt','--profile',prof,'--dialect','f5-irules',p],capture_output=True,text=True).stdout.split('\n\n\n# ---')[0]
        open(p+'.o','w').write(o);res.append((prof,run(p+'.o'),o))
    d=subprocess.run([S+b,'diag','--dialect','f5-irules',p],capture_output=True,text=True).stdout
    return k,b,want,res,[c for c in('W211','W220') if c in d]
if __name__=='__main__':
    g=sys.argv[1]
    for b in sys.argv[2:]:
        I=[(n,k,s,b) for n,(k,s) in enumerate(P.items()) if k.startswith(g[0]) and (len(g)==1 or n%int(g[2])==int(g[1]))] if g!='D' else [(1000+n,'D.'+k,s,b) for n,(k,s) in enumerate(DEAD.items())]
        with ThreadPoolExecutor(4) as e:R=list(e.map(f,I))
        if g=='D':
            for k,_,w,r,d in R:print(b,k,'same' if r[1][1]==w else 'DIFF',d,'removed' if r[1][2].count('set ')<P.get(k,DEAD[k[2:]]).count('set ') else 'kept')
            continue
        bad=[(k,p) for k,_,w,r,d in R for p,o,_x in r if o!=w];fd=[k for k,_,w,r,d in R if 'W211' in d]
        print(g,b,len(R),'programs, wrong',len({k for k,_ in bad}),'std',sum(p=='standard' for _,p in bad),'W211',len(fd),'err-in-orig',sum('ERR' in r[2] or 'invalid command' in r[2] for r in R))
        open(f'out-{g}-{b}','w').write('\n'.join(map(str,bad))+'\nW211 '+' '.join(fd))
