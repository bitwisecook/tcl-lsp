import sys,itertools,subprocess,re,os,collections;sys.path.insert(0,'../w299');import val
P={}
# 3308 last command result
B={'if':'if {$n > 5} {puts x}','ifelse':'if {$n > 5} {puts x} elseif {$n > 6} {puts y}','sw':'switch $n {5 {puts x}}','swd':'switch -- $n 5 {puts x}','for':'for {set i 0} {$i<0} {incr i} {puts x}','wh':'while {$n > 5} {puts x}','set':'set z 7','setn':'set z $n','fe':'foreach q {} {puts x}','ifc':'if {0} {puts x}','inc':'set z 1; incr z','seto':'set n 9'}
U={'ang':'proc p {} {set n 2\n%s\n}\nputs <[p]>','arg':'proc p {n} {set k [string length $n]\n%s\n}\nputs <[p 2]>','in':'proc p {} {set n 2\nif {[info exists ::t]} {%s}\n}\nset t 1\nputs <[p]>','lam':'puts <[eval {set n 2\n%s}]>','ns':'namespace eval q {proc p {} {variable w; set n 2\n%s}}\nset r [q::p]; puts <$r>','ca':'proc p {} {set n 2\n%s}\ncatch {p} m; puts <$m>'}
for (b,x),(u,y) in itertools.product(B.items(),U.items()):P[f'08.{b}.{u}']=y%x
# 3310 dead chain kept reader
R={'o113':'if {0 + $b} {puts $b}','neg':'if {!!$b} {puts y}','cmp':'if {$b == 0} {puts z}','and':'puts [expr {$b & 1 & 1}]','add':'puts [expr {$b + 0}]','str':'if {[string length $b] > 0} {puts l}','or':'puts [expr {0 || $b}]'}
D={'ab':'set a 1; set b $a','abc':'set a 1; set c $a; set b $c','ex':'set a 100; set b [expr {$a}]','ex2':'set a 1; set b [expr {$a+1}]','ap':'set a x; append a y; set b $a','lst':'set a 1; set b [list $a $a]','if':'set a 1; if {$a} {set b $a}'}
for (r,x),(d,y) in itertools.product(R.items(),D.items()):
    P[f'10.{r}.{d}.a']=f'proc p {{b}} {{\n{x}\n{y}\nreturn ok\n}}\nputs [p 1]\nputs [p 0]'
    P[f'10.{r}.{d}.w']=f'proc p {{b}} {{\nset i 0\nwhile {{$i < 2}} {{incr i\n{x}}}\n{y}\nreturn ok\n}}\nputs [p 1]'
# 3312 bare word bodies
for i,c in enumerate(['$b eq ""','$b > 5','0','$b == 2']):
  for w in ('break','continue','return','bye','{break}','"break"'):
    for t in ('if {%s} %s','if {%s} then %s','if {%s} %s else {puts e}','if {$i == 7} {puts s} elseif {%s} %s','if {%s} {puts q} else %s','while {%s} %s'):
      P[f'12.{i}.{w}.{t[:22]}']='proc bye {} {puts bye}\nproc p {} {foreach i {1 2} {set b 5; set b 1; %s; puts $i}; puts end}\np'%(t%(c,w))
# 3334
cm=['if {1} {puts a; # note}; puts b','if {1} {puts a\n# note\n}; puts b','if {0} {puts z} else {puts a ;# note}; puts b','switch a {a {puts a; # n\n}}; puts b','switch a a {puts a; # n}; puts b','for {set i 0} {0} {} {}; if {1} {# only}; puts b','if {1} {puts a; # note \\\nmore\n}; puts b','if {1} {puts "x # y"}; puts b']
st=['if {1} {\n        puts "a\n        b"\n    }','if {1} {\n        puts {a\n    b\n            c}\n    }','switch a {a {\n            puts "a\n  b"\n        }}','if {1} {\n        puts [string length "a\n        b"]\n    }','if {1} {\n\tset x "q\n\t\tr"\n\tputs $x\n    }','if {1} {\n        puts a\\\n            b\n    }','if {1} {\n        foreach q {1 2} {\n            puts "$q\n              z"\n        }\n    }']
for i,x in enumerate(cm+st):
    P[f'34.{i}.top']=x;P[f'34.{i}.proc']='proc p {} {\n    %s\n}\np'%x;P[f'34.{i}.res']='proc p {} {\n    %s\n    return k\n}\nputs [p]'%x;P[f'34.{i}.nest']='proc p {} {\n    foreach w {1 2} {\n        %s\n    }\n}\np'%x
# 3302
F={'lap':'lappend acc $n; if {$n == 0} {return $acc}','ex':'if {$n == 0} {return [info exists seen]}; set seen 1','app':'append s $n; if {$n == 0} {return $s}','inf':'if {$n == 0} {return [info level]}','loc':'if {$n == 0} {return [llength [info locals]]}; set v 1','arr':'set a($n) 1; if {$n == 0} {return [array size a]}','uns':'if {$n == 0} {return [catch {unset w}]}; set w 1','inc':'if {![info exists c]} {set c 0}; incr c; if {$n == 0} {return $c}','up':'upvar #0 g$n q; set q $n; if {$n == 0} {return $q}','plain':'if {$n == 0} {return z}; set t $n','gl':'global G; incr G; if {$n == 0} {return $G}','feo':'foreach e {1 2} {}; if {$n == 0} {return $e}','cat':'if {$n == 0} {return [catch {set y}]}; set y 3'}
T={'br':'return [f [expr {$n-1}]]','last':'f [expr {$n-1}]','two':'set m [expr {$n-1}]; return [f $m]','ife':'if {$n > 0} {return [f [expr {$n-1}]]} else {return x}','sw':'switch $n {99 {return q} default {return [f [expr {$n-1}]]}}'}
for (a,x),(t,y) in itertools.product(F.items(),T.items()):P[f'02.{a}.{t}']='set G 0\nproc f {n} {\n%s\n%s\n}\nputs [f 3]\nputs [f 0]'%(x,y)
# 3339 3350
for i,(b,o) in enumerate([(r'puts \$long',''),(r'puts \"\$long\"',''),(r'puts \[set long\]',''),(r'puts a\\tb',''),(r'puts \{x y\}',''),(r'puts $long','')]):
  for f in ('switch a "a {%s}"','switch -exact -- a "b {puts n} a {%s}"','switch b "a - b {%s}"','switch q "a {puts n} default {%s}"','set r [switch a "a {%s}"]'):
    P[f'39.{i}.{f[:24]}']='proc p {} {set long 1; %s}\nputs <[p]>'%(f%b)
S_={'cv':'$kind($name)','cc':'$kind(a$name)','cs':'$kind([set name])','ccc':'$kind(q)','sp':'$::K($name)','two':'$kind($name)$kind($name)','qu':'"$kind($name)"','cat':'x$kind($name)'}
O={'d':'{0 {return bad} default {# n\n}}','n':'{0 {return bad} x0 {return xb} 00 {return two}}','f':'{x* {return xb} 0* {return bad}}','np':'{1 {return one}}'}
for (s,x),(o,y) in itertools.product(S_.items(),O.items()):
  for op in ('-exact --','-glob --','--'):P[f'50.{s}.{o}.{op}']='set K(q) 0\nproc p {name} {\nset kind(q) 0; set kind(aq) 0\nswitch %s %s %s\nreturn ok}\nputs [catch {p q} m]:$m'%(op,x,y)
if __name__=='__main__':
    from concurrent.futures import ThreadPoolExecutor
    K=os.environ.get('K','').split();P={k:x for k,x in P.items() if not K or k[:2] in K};tag=''.join(K)
    v,prof=sys.argv[1:3];bins=sys.argv[3:];os.makedirs('t',exist_ok=True)
    def f(z):
        i,(k,s)=z;a=f't/{v}{prof}{tag}{i}.tcl';open(a,'w').write(s+'\n');w=val.run(['tclsh'+v,a]);r=[]
        for b in bins:
            o=val.opt(b,v,a,prof);open(a+'o','w').write(o.split('\n\n\n# ---')[0]);r.append(val.run(['tclsh'+v,a+'o']))
        return k,w,r
    n=collections.Counter();g=[collections.Counter() for _ in bins];out=[]
    with ThreadPoolExecutor(2) as e:
        for k,w,r in e.map(f,enumerate(P.items())):
            c=k[:2];n[c]+=1
            for i,x in enumerate(r):g[i][c]+=x==w
            if r[-1]!=w:out.append(f'{k}: want {w[:70]!r} got {r[-1][:70]!r}')
    print(v,prof,sum(n.values()),*[f'{b[-9:]}: {sum(q.values())} '+' '.join(f'{c}={q[c]}/{n[c]}' for c in n) for b,q in zip(bins,g)],sep='\n ')
    open(f'out-{v}-{prof}-{tag}','w').write('\n'.join(out))
