# p.py V new old: warnings about calls, against what tclsh does. A program that runs clean must have none; one that fails on the call should have one.
import sys,os,subprocess,tempfile,re,collections
from concurrent.futures import ThreadPoolExecutor
V=sys.argv[1];B=sys.argv[2:];P={}
C={'plain':'oo::class create C {constructor {{a 1}} {variable s $a}; method m {x} {return m$x}; method z {} {my m 1}; destructor {}}','sub':'oo::class create P {method m {x} {return p$x}}\noo::class create C {superclass P; constructor {{a 1}} {}; method z {} {next2}; method next2 {} {return n}}','mix':'oo::class create M {method m {x} {return x$x}}\noo::class create C {mixin M; constructor {{a 1}} {}; method z {} {my m 2}}','def':'oo::class create C\noo::define C method m {x} {return $x}\noo::define C {constructor {{a 1}} {}; method z {} {return 1}}','unk':'oo::class create C {constructor {{a 1}} {}; method z {} {return z}; method unknown {n args} {return u$n}}','fwd':'oo::class create C {constructor {{a 1}} {}; forward m ::string length; method z {} {return z}}','exp':'oo::class create C {constructor {{a 1}} {}; method m {x} {return $x}; method z {} {return z}; unexport z; method Up {} {return U}; export Up}','ren':'oo::class create C {constructor {{a 1}} {}; method m {x} {return $x}; method z {} {return z}; renamemethod z zz}' ,'dyn':'oo::class create C {constructor {{a 1}} {}; method z {} {return z}}\nset mm m\noo::define C method $mm {x} {return $x}','ns':'namespace eval n {oo::class create C {constructor {{a 1}} {}; method m {x} {return $x}; method z {} {return z}}; namespace export C}\nnamespace import n::C','sing':'oo::class create C {constructor {{a 1}} {}; method m {x} {return $x}; method z {} {return z}; self method mk {} {return [my new]}}','help':'proc defm {c n a b} {oo::define $c method $n $a $b}\noo::class create C {constructor {{a 1}} {}; method z {} {return z}}\ndefm C m x {return $x}'}
O={'new':'set o [C new]','newa':'set o [C new 5]','newx':'set o [C new 5 6]','cr':'C create o1; set o o1','crd':'C create ob\nset o ::ob','if':'if {[clock seconds]} {set o [C new]} else {set o [C new 3]}','obj':'set o [C new]; oo::objdefine $o method q {} {return Q}','cp':'set o [oo::copy [C new]]','mk':'proc mk {} {return [C new]}; set o [mk]'}
U={'m1':'$o m 1','m0':'$o m','m2':'$o m 1 2','z':'$o z','nope':'$o nope','q':'$o q','des':'$o destroy; $o z','des2':'$o destroy; catch {$o z}; set o [C new]; $o z','cl':'info class methods C; $o z','up':'$o Up','vn':'$o varname s','mk':'C mk','isa':'info object isa object $o','fe':'foreach x {1 2} {$o m $x}','pr':'proc p {c} {$c m 1}; p $o','pr2':'proc p {c} {$c m 1 2 3}; p $o','un':'unset o; $o z','ov':'set o string; $o length abc'}
if V>='8.6':
  for c,x in C.items():
    for o,y in O.items():
      for u,z in U.items():P[f'O.{c}.{o}.{u}']=x+'\n'+y+'\n'+z+'\n'
D={'interp':'interp create i','ns':'namespace eval k {proc f {a} {return $a}}','proc':'proc f {a {b 2}} {return $a$b}','if':'proc if {a} {return X$a}','ifn':'namespace eval k {proc if {a} {return X$a}; proc g {} {if 5}}'}
E_={'k1':'k::f 1','k0':'k::f','kn':'k::nope','kd':'namespace delete k; k::f 1','kd2':'catch {namespace delete k}; k::f 1','kr':'proc d {} {namespace delete k}; d; k::f 1','ks':'set s {namespace delete k}; eval $s; k::f 1','kc':'proc d {} {namespace delete k}; k::f 1; d','kdr':'namespace delete k; namespace eval k {proc f a {return 2}}; k::f 1','kq':'proc d n {namespace delete $n}; d k; k::f 1'}
for e,z in E_.items():P['N.'+e]=D['ns']+'\n'+z+'\n'
E2={'f1':'f 1','f3':'f 1 2 3','fr':'rename f g; g 1','fr2':'rename f g; f 1','frs':'proc d {} {rename f {}}; d; f 1','frc':'proc d {} {rename f {}}; catch d; f 1','fri':'if {[clock seconds]} {rename f {}}; f 1','frp':'proc d {} {rename f {}}; proc e {} {proc f {} {return 9}}; d; e; f','fe':'foreach n {f} {rename $n {}}; f 1','ex':'rename f {}; if {[llength [info commands f]]} {f 1}','ca':'rename f {}; catch {f 1}','ev':'eval rename f {}; f 1','un':'rename f {}; proc unknown args {return U}; f 1','al':'rename f {}; interp alias {} f {} list; f 1'}
for e,z in E2.items():P['F.'+e]=D['proc']+'\n'+z+'\n'
E3={'ev':'i eval {set x 1}','q':'set r [interp eval i {foo}]','q2':'puts [interp eval i {string length abc}]','al':'interp alias i foo {} list; i eval {foo 1}','al2':'puts [interp eval i {foo 1}]','pr':'i eval {proc foo {} {return 1}}; puts [i eval foo]','de':'interp delete i; i eval {set x 1}','de2':'interp delete i; interp eval i {set x 1}','sf':'interp create -safe j; j eval {open x}','sf2':'interp create -safe j; puts [j eval {llength {a b}}]','hi':'interp hide i set; i eval {set x 1}','hi2':'interp hide i set; i invokehidden set x 1','ex':'i eval {rename string {}}; i eval {string length a}','pt':'interp create {i k}; interp eval {i k} {set x 1}','pt2':'interp eval {i nok} {set x 1}'}
for e,z in E3.items():P['I.'+e]=D['interp']+'\n'+z+'\n'
E4={'f1':'if 5','f2':'if {1} {puts a}','k':'k::g','k2':'k::if 3','top':'if {1} {puts a} else {puts b}'}
for d in('if','ifn'):
  for e,z in E4.items():
    if d=='if' and e[0]=='k':continue
    P[f'E.{d}.{e}']=D[d]+'\n'+z+'\n'
SW='string|match|a*|abc;string|match|-nocase|A|a;lsearch|-exact|{a b}|a;lsort|-integer|{2 1};switch|--|a|{a {set q 1}};switch|-exact|--|a|a|{set q 1};switch|-glob|a|{a* {set q 1}};regexp|--|a|a;regexp|-nocase|A|a;regsub|--|a|a|b;regsub|-all|a|aa|b|v;string|is|integer|-strict|1;string|is|integer|1;lsort|-command|foo|{};lsort|-index|0|{{a b}};glob|-nocomplain|x*;glob|-nocomplain|--|x*;unset|-nocomplain|zz;unset|-nocomplain|--|zz;return|-code|ok|5;puts|-nonewline|x;puts|-nonewline|stdout|x;puts|a|b|c;fconfigure|stdout;fconfigure|stdout|-buffering;file|delete|--|/nonexist;file|copy|a;subst|-nocommands|a;subst|-foo|a;string|map|{a b}|a;string|map|-nocase|{a b}|a;clock|format|0|-gmt|1;lsearch|-foo|{a}|a;switch|a;regexp|a;regsub|a|b;string|match|a;exec|--;encoding|names;after|cancel|x;info|exists;info|exists|x;info|args;namespace|eval;namespace|which|-command|set;namespace|which|-variable|x;array|get|x;array|size|x;array|names|x|-exact|y;array|foo|x;dict|create|a;dict|get|{a 1}|a;dict|for|{k v}|{a 1}|{};binary|format|a|b;binary|scan|a|a|v;scan|1|%d;split|a;join|a|b|c;linsert|{a}|0|b;linsert|{a};lreplace|a|0|0;lrange|a|0;upvar|1;global|x;variable|x;incr|q;incr|q|1|2;append|v;lappend|v;time|{};time|{}|1|2;trace|info|variable|x;eof|stdin;eof;tell|stdin;seek|stdin;open;close;format;format|a;expr;expr|1;error;error|a|b|c|d;while|1;for|a|b|c;foreach|x;foreach|x|{}|{};catch;eval;uplevel;concat;list;lindex;lindex|a;llength;llength|a|b;string|length;string|repeat|a|2;string|first|a|b;string|first|a|b|c;string|range|abc|0|1;string|trim|a;string|trim|a|b|c;string|bytelength|a;lassign|{a b}|x|y;lassign|{a};lrepeat|2|a;lreverse|{a b};lset|zz|0|1;chan|names;chan|puts|a;apply|{{} {}};tailcall|foo;try|{};try|{}|finally|{};lmap|x|{a}|{};string|cat|a|b;string|cat'.split(';')
for i,x in enumerate(SW):P[f'R.{i}.'+x.split('|')[0]]=x.replace('|',' ')+'\n'
def f(k):
    s=P[k];d=tempfile.mkdtemp();p=d+'/a.tcl';open(p,'w').write(s)
    r=subprocess.run(['/usr/local/bin/tclsh'+V,p],capture_output=True,text=True,timeout=20,stdin=subprocess.DEVNULL);e=r.stderr.split('\n')[0]
    w=[]
    for b in B:
        q=subprocess.run(['../../bin/tcl-'+b,'diag','--dialect','tcl'+V,p],capture_output=True,text=True).stdout
        w.append(sorted({(m[1],m[2]) for m in re.finditer(r':(\d+):\d+: \w+ +([A-Z]+\d+) ',q) if m[2] in('W123','W140','W124','W141','W142','W138','W139') or m[2][0]=='E' or m[2] in ('W147','W152','W001','W002','W115')}))
    return k,e,w
E=re.compile('unknown method|wrong # args|invalid command|not found|does not exist|bad option|unknown or ambig|unknown sub|doesn.t exist|could not find|ambiguous')
with ThreadPoolExecutor(8) as e:L=list(e.map(f,P))
c=collections.Counter();out=[]
for k,e,w in L:
    kind='fails' if E.search(e) else ('clean' if not e else 'other')
    n,o=w[0],w[-1];st=lambda x:'warn' if x else 'none';c[k[0],kind,'new '+st(n),'old '+st(o)]+=1
    out.append((k,kind,e[:90],n,o))
print(V,len(P));[print(' ',*x,n) for x,n in sorted(c.items())]
open(f'out-{V}','w').write('\n'.join(map(repr,out)))
for k,kind,e,n,o in out:
    if kind=='clean' and n and n!=o or kind=='fails' and o and not n:print('WORSE',k,e,n,o)
