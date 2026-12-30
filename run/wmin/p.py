# p.py I/N bins..: original against `tcl minify` (three levels) under tclsh; V = release
import subprocess,sys,os,itertools
from concurrent.futures import ThreadPoolExecutor
V=os.environ.get('V','8.6');T='/tmp/steward/bin/tclsh9.1' if V=='9.1' else '/tmp/steward/bin/tclsh'+V
NM=['value','{a b}','a\\ b','::g','n::v','{$x}','a-b','été','a\\x41','{a(1)}','_','{}','x1','if','{a"b}','{a;b}','{a#b}']
RD=lambda n:{'value':'$value','::g':'$::g','n::v':'$n::v','_':'$_','x1':'$x1','if':'$if'}.get(n,'[set '+n+']')
BR=lambda n:'${'+n[1:-1]+'}' if n[0]=='{' and '(' not in n and '$' not in n else RD(n)
VA=['1','010','0x1F','1.50','1e3','{a  b}','"a  b"','"x\\ty"','{}','{#c}','"a;b"','"q\\"r"','{\\n}','"\\{"','007','" 5 "','a\\ b','\\x41b','1.','true']
W={'top':'%s','proc':'proc longname {arg other} {%s}\nputs [catch {longname 1 2} m]:$m','proca':'proc longname {{arg 5} args} {\n    # comment }\n    %s\n}\nputs [catch {longname} m]:$m','ns':'namespace eval n {variable v 3; %s}','if':'if {1} {\n  %s\n} else {\n  puts no\n}','sw':'switch -- a {\n  a {%s}\n  default {puts d}\n}','fe':'foreach item {1 2} {\n%s\n}','cat':'puts [catch {%s} msg]\nputs $msg','ev':'eval {%s}','ap':'puts [apply {{long} {%s}} 4]'}
B={'sr':'set %n %v; puts [string length %r]:%r','sb':'set %n %v; puts "<%b>"','sc':'set %n %v; puts "a%b\\$c"','inc':'set %n %v; puts [catch {incr %n} m]:$m','ex':'set %n %v; puts [catch {expr {%r + 1}} m]:$m','ex2':'set %n %v; puts [catch {expr {%r eq {1} || (1 < 2)}} m]:$m','li':'set %n %v; puts [list %r %r]','ap':'set %n %v; append %n z; lappend %n q; puts %r','up':'set %n %v; upvar 0 %n other2; set other2 [string length $other2]; puts %r','un':'set %n %v; unset %n; puts [info exists %n]','lit':'puts %v; puts [list %v]; puts [string length %v]','cm':'puts %v ;# trailing\n# full line\nputs [string trim %v]','cont':'puts [list %v \\\n   %v \\\n  c]','exn':'puts [expr {(%v) eq "1"}]','neg':'puts [catch {expr {-(-%v)}} m]:$m','cmp':'puts [catch {expr {!(%v == 1) && ~3 < - -2}} m]:$m','tern':'puts [catch {expr {%v > 0 ? "p q" : {n}}} m]:$m','numc':'puts [catch {expr {%v}} m]:$m; puts [catch {expr %v} m]:$m','sub':'puts [subst {a[string length %v]b}]','subn':'puts [subst -nocommands {a[x]b\\t}]','sws':'switch -exact -- %v {1 {puts one} 010 - 0x1F {puts oct} default {puts other}}','rg':'puts [regexp {^\\s*[a-z ]+$} %v]','fo':'for {set i 0} {$i < 2} {incr i} {puts $i%v}','ifx':'if {%v eq {1} } { puts y } elseif { [string length %v] > 3 } { puts z } else { puts w }','semi':'puts %v; puts b;; puts c;'}
X={}
for (b,y),(w,x) in itertools.product(B.items(),W.items()):
    for i,n in enumerate(NM if '%n' in y else ['-']):
        for j,v in enumerate(VA):
            if '%n' in y and (i*7+j*3+len(w)+len(b))%6:continue
            z=y.replace('%n',n).replace('%v',v)
            if n!='-':z=z.replace('%r',RD(n)).replace('%b',BR(n))
            X[f'{b}.{w}.{i}.{j}']=x.replace('%s',z)+'\n'
L_={'a':[],'b':['--compact'],'c':['--aggressive']}
def run(p):
    try:r=subprocess.run([T,p],capture_output=True,timeout=10)
    except subprocess.TimeoutExpired:return 'timeout'
    return r.returncode,r.stdout,b'' if r.returncode==0 else r.stderr.split(b'\n')[0]
def f(k):
    p=f't/{V}-{k}.tcl';open(p,'w').write(X[k]);w=run(p);o=[]
    for b in sys.argv[2:]:
        for l,a in L_.items():
            q=f't/{V}-{k}-{b}{l}.tcl';s=subprocess.run(['../../bin/tcl-'+b,'minify','--dialect','tcl'+V]+a+[p],capture_output=True);
            open(q,'wb').write(s.stdout);g=run(q)
            if s.returncode or g!=w:o.append((b,l,k,w,g,s.stderr[:80]))
    return o
i,n=map(int,sys.argv[1].split('/'));K=list(X)[i::n]
with ThreadPoolExecutor(6) as e:L=[r for o in e.map(f,K) for r in o]
print(V,len(X),len(K))
for b in sys.argv[2:]:
    for l in L_:
        r=[x for x in L if x[:2]==(b,l)];c={}
        for x in r:c[x[2].split('.')[0]]=c.get(x[2].split('.')[0],0)+1
        print(' ',b,l,'wrong',len(r),c)
open(f'out-{V}-{"-".join(sys.argv[2:])}-{i}','w').write('\n'.join(map(repr,L)))
