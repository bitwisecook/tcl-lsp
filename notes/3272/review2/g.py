import random,sys,pickle
from h import *
random.seed(int(sys.argv[1])); N=int(sys.argv[2])
R=random.choice
WORDS=['$v','"$v q"','{$v}','[list $v q]','$v\\ q','"q $v"','[list q $v]','[set v]','[set w2]','[lindex $names 0]','$names','${v}','"${v} q"','"$v $u"','$arr(k)','"$arr(k) q"','[string trim $v]','"[set v] q"','"q [set v]"','{n q}','n','"$v n"','"n $v"','::$v','::ns::$v','"::ns::$v q"','a2($k)','"a2($k) q"','[set $w]','[set $w]\\ q','"x$v q"','[incr cnt; set v]','[set v u]','[set u 9; set v]','$c$d', '[list $v v]','"$v v"','"v $v"','[list $v names]']
W1=['$v','[set v]','[set w2]','${v}','$arr(k)','::$v','::ns::$v','a2($k)','a2([set k])','[set $w]','"$v"','$c$d','n','[set u 9; set v]','[set v u]']
def body():
    return R(['','','puts $n','puts "b$q"','break','incr cnt','set n 7','set v u','puts $v','unset -nocomplain n','continue','error E','incr n','set u 3','set k y'])
def form(ver,d=0):
    w=R(WORDS); w1=R(W1); b=body(); L=R(['{1 2}','{1 2}','{}','$l','{5}','[list 3 4]','{a b c d}'])
    F=[f'foreach {w} {L} {{{b}}}']*4+[f'foreach q {L} {w} {L} {{{b}}}',f'foreach {w} {L} q {{8 9}} {{{b}}}',f'foreach {w} {L} {R(WORDS)} {{6}} {{{b}}}',
     f'set {w1} 5',f'set {w1}',f'puts [set {w1}]',f'incr {w1}',f'append {w1} z',f'unset {w1}',f'unset -nocomplain {w1}',f'incr t [set {w1}]',f'incr t [incr {w1}]',f'incr t [unset -nocomplain {w1}]1',f'incr t 1[foreach {w} {L} {{{b}}}]',
     f'switch [set {w1}] {{41 {{{b}}} default {{puts dd}}}}',f'switch [foreach {w} {L} {{}}] {{{{}} {{{b}}}}}',f'if {{"[set {w1}]" eq "41"}} {{{b}}}',f'if {{"x[foreach {w} {L} {{}}]" eq "x"}} {{{b}}}',f'puts [expr {{"[incr {w1}]" + 1}}]',f'while {{"[incr {w1}]" < 45}} {{}}',
     f'if {{0}} {{}} elseif {{"[set {w1} 3]" eq "3"}} {{{b}}}',f'for {{set i 0}} {{$i < "[set {w1} 2]"}} {{incr i}} {{{b}}}',f'switch -glob -- "[incr {w1}]" {{4* {{{b}}}}}',
     f'upvar 0 {w1} m; set m 6',f'upvar 0 {w1} m; puts [info exists m]',f'upvar 0 {w1} m; incr m',f'upvar 0 {w1} m; unset -nocomplain m',f'upvar 0 {w1} m; catch {{puts $m}}',f'upvar 0 {w1} m; foreach m {{1 2}} {{}}',
     f'lassign {{7 8}} {w1} q',f'regexp b abc {w1}',f'catch {{error x}} {w1}',f'catch {{foreach {w} {L} {{{b}}}}} r; puts $r',f'incr t [llength [foreach {w} {L} {{{b}}}]]', f'if {{$t == 0}} {{foreach {w} {L} {{{b}}}}}',f'return [set {w1}]',f'return [foreach {w} {L} {{}}]']
    if ver!='8.4' and ver!='8.5':
        err=R(['error a','error a','error a b {X Y}','error a b {X Y}','','set n 7','return 3','set v u; error a','unset n; error b'])
        tail=R(['','',f' finally {{{body()}}}'])
        pat=R(['X','$c2','[list X]','{X Y}','"$c2 Y"','[set c2]','[set $w3]'])
        F+=[f'try {{{err}}} on error {w} {{{b}}}{tail}']*4+[f'try {{{err}}} trap {pat} {w} {{{b}}} on error {R(WORDS)} {{puts h2}}{tail}',f'try {{{err}}} trap {pat} {w} {{{b}}}{tail}',f'try {{{err}}} trap {pat} {{}} {{{b}}} on error {{}} {{puts h2}}{tail}',f'try {{{err}}} on ok {w} {{{b}}} on error {{}} {{}}',f'try {{{err}}} on error {w} - on ok {{}} {{puts ft}}',f'puts [try {{{err}}} on error {w} {{{b}}}]',f'lmap {w} {L} {{{b}}}',f'puts [lmap {w} {L} {{{b}; set z 1}}]',
          f'dict for {w} {{a b}} {{{b}}}',f'dict for {w} {{}} {{{b}}}',f'dict map {w} {{a b c d}} {{{b}}}',f'puts [dict map {w} {{a b c d}} {{{b}; set z 1}}]',f'dict filter {{a b c d}} script {w} {{{b}; expr 1}}',f'puts [dict filter {{a b}} script {w} {{expr 1}}]',f'dict filter {{a b}} key {w1}',f'dict set {w1} k 3',f'dict update dd a {w1} {{{b}}}']
    if ver[0]=='9':
        F+=[f'array for {w} a2 {{{b}}}',f'array for {w} em {{{b}}}',f'puts [array for {w} a2 {{{b}}}]',f'foreachLine {w1} $file {{{b}}}',f'foreachLine {w} $file {{}}',f'catch {{array for {w} a2 {{{b}}}}} r; puts $r']*2
    s=R(F)
    if d<2:
        z=random.random()
        if z<.1: s=f'catch {{{s}}} r; puts $r'
        elif z<.18: s=f'if {{[llength $l]}} {{{s}}}'
        elif z<.24: s=f'foreach g {{1 2}} {{{s}}}'
        elif z<.28: s=f'set j 0; while {{$j<2}} {{incr j; {s}}}'
        elif z<.31: s=f'foreach g {{}} {{{s}}}'
        elif z<.36: s=s+'\n'+form(ver,2)
    return s
AFTER=['puts "$n $n"','puts [info exists n]','set n 8; puts $n','set v 5; puts $v','puts $v$n','puts $names','puts $v','puts [info exists q]','puts [info exists v]','unset v','unset n','unset -nocomplain n; set n 2; puts $n','puts $u','puts $c$c2','puts $k','puts $a2(x)','set a2(x) 5; puts $a2(x)','puts $w$w2','set c2 4; puts $c2','puts $t','incr n; puts $n','puts $q','set k 1; puts $k','set names 6; puts $names','set u 2;puts $u','puts [expr {$n+1}]','if {$n == 41} {puts same}','set l 3; puts $l','puts $m','set m 3; puts $m','puts $cnt','puts $arr(k)','']
def prog(ver):
    vv=R(['n','n','n','u','v','q','cnt','names','l'])
    I={'n':'set n 41','v':'set v '+vv,'w':'set w v','w2':'set w2 n','w3':'set w3 c2','c2':'set c2 X','c':'set c n','d':'set d {}','names':'set names {'+R(['n q','n','u n','n v'])+'}','u':'set u 30','k':'set k x','a2':'set a2(x) 50; set a2(y) 51','em':'array set em {}','arr':'set arr(k) n','cnt':'set cnt 0','t':'set t 0','l':'set l {1 2}','file':'set file $::F','dd':'set dd {a b}'}
    f=form(ver); a='\n'.join(random.sample(AFTER,R([1,1,2,3])))
    used=[x for x in I if __import__('re').search(r'\$\{?'+x+r'\b|set '+x+r'\]|\b'+x+r'\b',f+a) or x in('n','v')]
    if 'w' not in used and '$w' in f: used.append('w')
    if '$file' not in f and 'file' in used: used.remove('file')
    ini=[I[x] for x in used]; 
    if random.random()<.12: ini=[x for x in ini if x!='set n 41']
    sty=R(['top','proc','proc','param','ns','nsproc','inl','lam'])
    pre='namespace eval ::ns {variable n 60}\n'+('set F [info script]\n' if 'file' in used else '')
    B='\n'.join(ini+[f,a])
    if sty=='top': return pre+B+'\nputs end\n'
    if sty=='proc': return pre+f'proc p {{}} {{\n{B}\n}}\nputs [p]\n'
    if sty=='param': 
        ini=[x for x in ini if not x.startswith('set v ')]; B='\n'.join(ini+[f,a]); return pre+f'proc p {{v}} {{\n{B}\n}}\nputs [p {vv}]\n'
    if sty=='ns': return pre+f'namespace eval ::ns {{\n{B}\n}}\nputs $::ns::n\n'
    if sty=='nsproc': return pre+f'proc ::ns::p {{}} {{\n{R(["variable n","","global n","upvar 0 ::ns::n n"])}\n{B}\n}}\nputs [::ns::p]\nputs $::ns::n\n'
    if sty=='lam': return pre+f'proc q {{}} {{\nset n 1\nset r [p]\nputs $n$r\n}}\nproc p {{}} {{\n{B}\n}}\nq\nq\n'
    ini2=[x for x in ini if not x.startswith('set v ')]
    return pre+f'proc h {{v}} {{\n'+'\n'.join(ini2+[f])+f'\n}}\nproc p {{}} {{\nset n 41; set v {vv}\nh $v\n{R(["puts $n","puts $v",""])}\n}}\np\n'
vers=['8.6']*5+['9.0']*3+['8.5','8.4','9.1']
if __name__=='__main__':
    P=set()
    while len(P)<N:
        v=R(vers); P.add((prog(v),v))
    r=run(sorted(P),d=True,w=4)
    pickle.dump(r,open(f'r{sys.argv[1]}.pk','wb'))
    from collections import Counter
    c=Counter()
    for x in r: c['okrun' if x[2][-1]==0 else 'errprog']+=1; [c.update([b+('OPTFAIL' if y[0]=='OPTFAIL' else 'ok' if y[0] else 'trace' if y[3] else 'WRONG')]) for b,y in x[3].items()]
    print(c)
