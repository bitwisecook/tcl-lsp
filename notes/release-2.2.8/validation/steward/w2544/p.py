# tclvm against tclsh: the try set, nested try/loops/catch, dict update with exits, ${a($i)}, ** operand, continue in a step, adjacent operands
import subprocess,sys,os,re,importlib.util
from concurrent.futures import ThreadPoolExecutor
sp=importlib.util.spec_from_file_location('q','../wtry/p.py');q=importlib.util.module_from_spec(sp);sp.loader.exec_module(q)
S='/Users/jimd/src/tcl-lsp-steward/bin/tclvm-';V=os.environ.get('V','8.6');v=float(V)
X={}
if v>=8.6:
  X.update({'T.'+k:s for k,s in q.P.items()})
  J={'ret':'return r1','retc':'return -code error rc','ret2':'return -level 0 l0','brk':'break','cnt':'continue','err':'error E','thr':'throw {A B} t','ok':'set z ok','rcb':'return -code break','c7':'return -code 7 c7','tail':'tailcall list tc','opt':'return -options {-code error -errorcode {X Y}} oo'}
  O={'tf':'try {%s} finally {puts F}','te':'try {%s} on error {e o} {puts "e=$e [dict get $o -code]"} finally {puts F}','tt':'try {%s} trap {A} {m o} {puts "t=$m [dict get $o -errorcode]"} trap X {m} {puts x$m}','tall':'try {%s} on ok m {puts ok$m} on error m {puts er$m} on return m {puts re$m} on break {} {puts br} on continue {} {puts co} on 7 m {puts 7$m}','hx':'try {error a} on error {} {%s} finally {puts F}','fx':'try {set z 1} finally {%s}','fxe':'try {error a} finally {%s}','nest':'try {try {%s} finally {puts I}} on error m {puts o$m} finally {puts F}','cat':'set c [catch {try {%s} finally {puts F}} m]; puts c$c,$m','rethrow':'try {%s} on error {m o} {return -options $o "re$m"}','val':'puts "v=[try {%s} on error m {set m}]"','dash':'try {%s} on break {} - on continue {} - on error {} {puts D}'}
  L={'fe':'foreach i {1 2} {puts i$i; %s; puts a$i}','wh':'set i 0; while {[incr i] < 3} {puts i$i; %s; puts a$i}','for':'for {set i 0} {$i < 2} {incr i} {puts i$i; %s; puts a$i}','lm':'puts [lmap i {1 2} {puts i$i; %s; set i}]','no':'%s','ev':'foreach i {1 2} {eval {%s}; puts a$i}','dfo':'dict for {i w} {1 a 2 b} {puts i$i; %s; puts a$i}','sw':'foreach i {1 2} {switch $i {1 {%s} default {puts d}}; puts a$i}'}
  for j,x in J.items():
    for o,y in O.items():
      for l,z in L.items():
        X[f'N.{l}.{o}.{j}']='proc p {} {'+z.replace('%s',y.replace('%s',x))+'; return end}\nputs [catch {p} m]:$m\nputs [catch {p} m o]:[dict get $o -code]:[dict get $o -level]\n'
if v>=8.5:
  J2={'ret':'return $v','retb':'return $v; set v 9; puts x','brk':'break; set v 9','cnt':'continue; set v 9','err':'error E; set v 9','set':'set v 5','uns':'unset v','ife':'if {$v > 0} {return y; puts x} else {set v 3; set q 1}','cat':'catch {return 1; puts x}; set v 6','nest':'dict update d b w {return $w; set w 8}; set v 2'}
  for j,x in J2.items():
    for w,y in {'up':'dict update d a v {%s}','up2':'dict update d a v b w {%s}','wi':'dict with d {set v $a; %s}','fr':'dict for {k v} $d {%s}'}.items():
      for l,z in {'no':'%s','fe':'foreach i {1 2} {%s}','ca':'puts [catch {%s} m]$m'}.items():
        X[f'D.{l}.{w}.{j}']='proc p {} {set d {a 1 b 2}; '+z.replace('%s',y.replace('%s',x))+'; return $d}\nputs [catch {p} m]:$m\n'
A={'br':'${a($i)}','brq':'"<${a($i)}>"','brs':'${a(x y)}','brp':'${a(1)}$i','bre':'[expr {${a($i)}}]','brl':'[list ${a([bad])} b]','brb':'${a(\\x)}','bri':'[incr i ${a($i)}]'}
for k,x in A.items():
  for w,y in {'p':'proc p {} {%s}\nputs [catch {p} m]:$m\n','g':'%s\n','c':'proc p {} {puts [catch {%s} m]:$m}\np\n'}.items():
    X[f'A.{k}.{w}']=y.replace('%s','set i 1; set a(1) one; set {a($i)} lit; set {a(x y)} sp; set {a([bad])} cm; set {a(\\x)} bs; set r '+x+'; puts $r')
OP=['010','0x10','1.0','1e3','" 7 "','007','0b11','0o17','1','-3','"+5"','abc','{}','2147483648','9223372036854775807','99999999999999999999']
if v>=8.5:
  for a in OP:
    for i,e in enumerate(['%s ** 1','%s ** 0','%s ** 2','1 ** %s','%s * 1','%s + 0','-%s','+%s','%s ** -1']):
      for w,y in {'l':'puts [catch {expr {'+e.replace('%s',a if a[0] in '"{' else (a if a!='abc' else '"abc"'))+'}} m]:$m\n','v':'proc p {x} {expr {'+e.replace('%s','$x')+'}}\nputs [catch {p '+(a)+'} m]:$m\n'}.items():X[f'P.{OP.index(a)}.{i}.{w}']=y
B={'fc':'for {set i 0} {$i < 2} {incr i} {for {set j 0} {$j < 2} {incr j; %s} {puts $i$j}; puts a$i}','fw':'set i 0; while {$i < 2} {incr i; for {set j 0} {$j < 2} {incr j; %s} {puts $i$j}; puts a$i}','ff':'foreach i {1 2} {for {set j 0} {$j < 2} {incr j; %s} {puts $i$j}; puts a$i}','f1':'for {set j 0} {$j < 2} {incr j; %s} {puts $j}','fi':'foreach i {1 2} {for {%s} {$i < 0} {} {}; puts a$i}','ft':'foreach i {1 2} {if {[%s]} {}; puts a$i}'}
for b,x in B.items():
  for j in ('continue','break','return 5','error E','if {$j} continue','catch continue','eval continue','eval {break}'):
    for w,y in {'p':'proc p {} {%s; return end}\nputs [catch {p} m]:$m\n','c':'proc p {} {puts [catch {%s} m]:$m}\np\n','g':'puts [catch {%s} m]:$m\n'}.items():
      X[f'B.{b}.{j.replace(" ","_").replace("$","").replace("{","").replace("}","")}.{w}']='set j 0\n'+y.replace('%s',x.replace('%s',j))
E=['[id 1][id 2]','[id 1] [id 2]','$x[id 1]','$x $x','1 2','"a""b"','[id 1]"b"','{a}{b}','"a" eq "a" "b"','[id 1]+[id 2]','([id 1])([id 2])','-[id 1]','[id 1]a','$x$x','[id 1]\t[id 2]','[id 1]\n[id 2]','max(1 2)','max(1,[id 2])','!$x $x']
for i,e in enumerate(E):
  for w,y in {'b':'expr {%s}','q':'expr %s','if':'if {%s} {puts t} else {puts f}'}.items():
    if w=='q' and '\n' in e: continue
    X[f'E.{i}.{w}']='proc id {x} {return $x}\nproc p {x} {'+y.replace('%s',e)+'}\nputs [catch {p 3} m]:[string range $m 0 60]\n'
def tc(c):
    try:r=subprocess.run(c,capture_output=True,text=True,timeout=10)
    except subprocess.TimeoutExpired:return 99,'timeout',''
    return r.returncode,r.stdout,r.stderr.split('\n')[0]
def f(a):
    k,s,b=a;p=f't/{V}-{b}-{k}.tcl';open(p,'w').write(s);w=tc([('/opt/homebrew/bin/tclsh9.1' if V=='9.1' else f'/usr/local/bin/tclsh{V}'),p])
    if w[0]==99:return k,'skip',w
    g=tc([S+b,'--tcl-version',V,p]);return k,('ok' if g[:2]==w[:2] else 'BAD'),(w,g)
if __name__=='__main__':
    i,n=map(int,sys.argv[1].split('/'))
    for b in sys.argv[2:]:
        I=[(k,s,b) for j,(k,s) in enumerate(X.items()) if j%n==i]
        with ThreadPoolExecutor(6) as e:L=list(e.map(f,I))
        bad=[r for r in L if r[1]=='BAD'];open(f'out-{V}-{b}-{i}of{n}','w').write('\n'.join(map(str,bad)));fam={}
        for r in bad:x='.'.join(r[0].split('.')[:2]);fam[x]=fam.get(x,0)+1
        print(V,b,len(X),len(L),'skip',sum(r[1]=='skip' for r in L),'wrong',len(bad),fam)
