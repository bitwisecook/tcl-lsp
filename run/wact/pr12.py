"""pr12: "Extract selection into proc" inside loops (KIND=loop) and "Inline proc" across namespaces (KIND=ns): KIND=loop N=60 SEED=1 J=2 python3 pr12.py SERVER 8.6
Every offered edit is applied and run; CHANGED must be 0 or as before. Prints also how often an action was offered."""
import gen,os,sys,random,re,collections,difflib
from concurrent.futures import ThreadPoolExecutor
K=os.environ.get('KIND','loop');N=int(os.environ.get('N',60));R=random.Random(int(os.environ.get('SEED',1)));P={}
def loop():
    v=['x','y','z'];S=lambda:R.choice(['set %s $i'%R.choice(v),'set %s 5'%R.choice(v),'incr %s'%R.choice(v),'append %s q'%R.choice(v),'puts $%s'%R.choice(v),'lappend o $%s'%R.choice(v),'set %s $%s'%(R.choice(v),R.choice(v)),'if {$i == 1} {set %s 3}'%R.choice(v),'if {$%s eq {5}} {puts five}'%R.choice(v),'if {[info exists w]} {puts $w}','set w $i','puts $%s'%R.choice(v),'puts $%s; set %s $i'%((R.choice(v),)*2),'if {$i > 1} {puts $%s}'%R.choice(v),'catch {incr %s}'%R.choice(v),'set %s [expr {$i * 2}]'%R.choice(v),'puts [set %s]'%R.choice(v),'if {$i == 2} continue','if {$i == 3} break','unset -nocomplain w'])
    def block(d):
        L=[]
        for _ in range(R.randint(2,4)):
            if d and R.random()<.2:
                h=R.choice(['foreach j {1 2} {','while {[incr k] % 3} {','for {set j 0} {$j < 2} {incr j} {','if {$i > 0} {','catch {'])
                L+=[h]+['  '+x for x in block(d-1)]+['}']
            else:L.append(S())
        return L
    h,t=R.choice([('foreach i {1 2 3} {','}'),('for {set i 0} {$i < 4} {incr i} {','}'),('while {[incr i] < 4} {','}'),('foreach i {1 2} {','}')])
    pre=[S() for _ in range(R.randint(0,1))];post=[S() for _ in range(R.randint(0,2))]
    b=['set x 1; set y 2; set z 3; set k 0; set i 0; set o {}']+pre+[h]+['  '+x for x in block(1)]+[t]+post+R.choice([['puts "$x $y $z $o $i"'],['puts "$o $i"'],['puts "$%s $o"'%R.choice(v)],['puts end'],[]])
    return 'proc fresh {} {}\nproc f {} {\n'+'\n'.join('  '+x for x in b)+'\n}\nputs [catch f r]:$r\n'
def ns():
    B=R.choice(['puts [g]','puts [g]x','puts "[g]x"','return [g]','puts [g][g]','set r [g]; puts $r','puts [::a::g]','puts [namespace current]','puts [namespace which g]','namespace eval sub {puts [namespace current]}','proc made {} {return made}; puts [namespace which made]','puts [info commands g]','puts [llength [info commands h*]]','variable v; puts $v','puts [string length [g]]','puts {g}','puts "a g b"','if {[g] eq {ag}} {puts yes}','eval g; puts [eval g]','puts [catch {g} m]$m','puts [expr {[g] eq {ag}}]','foreach q {1 2} {puts [g]}','set c g; puts [$c]','puts [uplevel 1 g]','puts [info level 0]','h {x y}','h "[g]"','puts "\\[g]"','puts [lindex [list [g] 2] 0]','puts plain','puts $p','puts [namespace code g]','namespace import -force ::b::i; puts [i]','puts [apply {{} {g}}]','puts [$p]','set z [list g]; puts [{*}$z]','switch [g] ag {puts A} default {puts D}','puts [string map {a b} [g]]','puts $p[g]$p','after 0 g; update; puts done','puts [namespace origin g]','trace add variable ::tv write g; puts t','rename h h2; h2 1; rename h2 h','puts [interp alias {} al {} g]'])
    par,arg=R.choice([('',''),('p',' g')]) if '$p' not in B else ('p',' g')
    q=R.choice(['f','a::f','::a::f']);W=R.choice(['global','b','a','proc','bproc','tmp']);call=(q if W=='a' else R.choice(['a::f','::a::f']) if W!='b' and W!='bproc' else '::a::f')+arg
    call=R.choice(['%s','%s','puts 1; %s','if 1 {%s}','set v 2\n  %s'])%call
    gl=R.choice(['','','proc g {} {return globalg}\n','proc h {x} {puts globalh$x}\n'])
    s=gl+'namespace eval b {namespace export i; proc i {} {return bi}; %s}\nnamespace eval a {\n  variable v 7\n  proc g {args} {return ag}\n  proc h {x} {puts "h$x"}\n  proc fresh {} {}\n  proc f {%s} {\n    %s\n  }\n}\n'%(R.choice(['','proc g {} {return bg}']),par,B)
    s+={'global':call,'tmp':'proc t {} {\n  %s\n}\nputs [catch t r]:$r'%call,'b':'namespace eval b {\n  %s\n}'%call,'a':'namespace eval a {\n  %s\n}'%call,'proc':'proc u {} {\n  %s\n  puts end\n}\nputs [catch u r]:$r'%call,'bproc':'proc b::u {} {\n  %s\n}\nputs [catch b::u r]:$r'%call}[W]+'\n'
    return s
while len(P)<N:
    s=(loop if K=='loop' else ns)();P[f'{K}.{len(P):04}']=s
def sels(t):
    pos=lambda o:{'line':t.count('\n',0,o),'character':o-t.rfind('\n',0,o)-1};s=set();h=t.index('proc fresh');L=[];o=0
    for l in t.split('\n'):
        if o>h and l.strip():L.append((o+len(l)-len(l.lstrip()),o+len(l)))
        o+=len(l)+1
    if K=='loop':
        for i in range(len(L)):
            for j in range(i,min(i+4,len(L))):s.add((L[i][0],L[j][1]))
    else:
        for m in re.finditer(r'[\w:]*\bf\b',t):s.add((m.start(),m.start()));s.add((m.end()-1,m.end()-1))
    return [{'start':pos(a),'end':pos(b)} for a,b in sorted(s)]
gen.P=P;gen.sels=sels
if __name__=='__main__':
    srv,V=sys.argv[1:3];c=collections.Counter();seen=0;pat=sys.argv[3] if len(sys.argv)>3 else '.';bad=[]
    with ThreadPoolExecutor(int(os.environ.get('J','2'))) as e:
        for base,o in e.map(gen.one,[(k,V,srv) for k in P if re.search(pat,k)]):
            for w,n,t,q,k,z in o:
                t2=re.sub(r"'[^']*'|\d+",'Q',t)[:60];c[w,t2]+=1
                if w not in('ok','meant'):bad.append((w,n,t,q,z,base))
    for (w,t),v in sorted(c.items()):print(f'{w:8}{v:6}  {t}')
    print(V,K,len(P),'programs',{w:sum(v for (x,_),v in c.items() if x==w) for w in('ok','meant','CHANGED','EDIT','EXC')})
    want='Extract' if K=='loop' else 'Inline'
    for w,n,t,q,z,base in sorted(bad,key=lambda b:(want not in b[2],b[1])):
        print('##',w,n,t,q and (q['start']['line']+1,q['end']['line']+1))
        if z:
            d=lambda a,b:'\n'.join('    '+l for l in difflib.unified_diff(a.split('\n'),b.split('\n'),n=0,lineterm='') if l[:3] not in('---','+++'))
            print(d(P[n],z));print('   OUTPUT');print(d(base,gen.run(z,V))[:300])
        else:print('   ',k)
