# big.py V new old...: large dictionaries and long strings, which the runtimes index: sharing, unset and set again, changes in loops, duplicate keys,
# nested values, and string commands on long texts with wide characters that change between the reads. Runs as p.py does.
import os,sys,re
s=open(os.path.join(os.path.dirname(os.path.abspath(__file__)),'p.py')).read();i=s.index("PRE='proc chg");j=s.index('i,n=map')
gen='''
KY=lambda:f'k{R.randint(0,69)}'
TXT=['string repeat abc 200','string repeat "a\\\\u00e9b" 150','string repeat "x\\\\u4e2d" 300','string repeat "\\\\u20ac" 400','string repeat z 1000']
def bop():
    x,y=d(),d();r=R.random()
    if r<.15:return f'dict set {x} {KY()} {val()}'
    if r<.30:return f'dict unset {x} {KY()}'
    if r<.38:q=KY();return f'dict unset {x} {q}; dict set {x} {q} back'
    if r<.46:return f'set {x} ${y}'
    if r<.52:return f'dict set {x} in {KY()} {val()}; set {y} [dict get ${x} in]; dict set {y} {KY()} s'
    if r<.58:return f'dict lappend {x} {KY()} w; dict incr {x} num'
    if r<.64:return f'dict for {{kk vv}} ${x} {{dict set {x} $kk [string length $vv]; dict unset {x} {KY()}}}'
    if r<.68:return f'dict for {{kk vv}} ${x} {{dict set {x} n$kk 1; if {{$kk eq "{KY()}"}} break}}'
    if r<.72:return f'set {x} [concat ${x} {{{KY()} dup {KY()} dup}}]; dict set {x} {KY()} z'
    if r<.76:return f'puts [dict exists ${x} {KY()}][catch {{dict get ${x} {KY()}}} q]$q'
    if r<.79:return f'set {x} [dict merge ${x} ${y}]'
    if r<.82:return f'set {x} [dict remove ${x} {KY()} {KY()}]'
    if r<.85:return f'dict update {x} {KY()} u {KY()} w {{set u 1; unset -nocomplain w}}'
    if r<.87:return f'array set ar ${x}; puts [array size ar]; unset ar'
    if r<.89:return f'set {x} [lrange ${x} 0 end]; dict append {x} {KY()} t'
    a,b=R.randint(0,1200),R.randint(0,1200)
    return R.choice([f'puts [string index $S {a}][string index $S {b}]',f'puts [string range $S {a} {a+R.randint(0,9)}]',f'append S [string index $S {a}]q; puts [string length $S][string index $S end]',f'set S [string replace $S {a} {a+3} "\\\\u00fcz"]; puts [string index $S {a}][string index $S end-2]',f'set T $S; append T {R.choice(["e","\\\\u4e00"])}; puts [string length $S][string length $T][string index $T end][string index $S end]',f'puts [string first b $S {a}],[string last a $S {b}]',f'set S [{R.choice(TXT)}]; puts [string index $S {a//2}]',f'puts [string bytelength [string range $S {a} end]]' if v<9 else 'puts 1'])
SHOW='foreach q {A B C} {if {[info exists $q]} {puts "$q=[set $q]"}}; puts [string length $S]'
P={}
for i in range(int(os.environ.get('N','300'))):
    n1=R.choice([20,33,64,70,130]);b='set A {}\\nfor {set i 0} {$i < %d} {incr i} {dict set A k$i $i}\\nset B $A; set C [dict create in $A k1 x]\\nset S [%s]\\n'%(n1,R.choice(TXT))
    b+=''.join(f'puts "{j} [catch {{{o}}} m]:$m"\\n{SHOW}\\n' for j,o in enumerate(bop() for _ in range(R.randint(8,25))))
    P[f'big{i:05}']='fconfigure stdout -encoding utf-8\\n'+(b if i%2 else 'proc p {} {\\n'+b+'}\\np\\n')
'''
exec(compile(s[:i]+gen+s[j:],'big','exec'))
