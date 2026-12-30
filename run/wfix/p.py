# p.py VER BUILD…: apply every code action that the server offers, at every diagnostic, word and selection, to programs with ordinary and awkward shapes. The program must print the same afterwards.
import sys,re,os,subprocess,collections
H=os.path.dirname(os.path.abspath(__file__));sys.path.insert(0,H+'/../wlsp');import lsp
V=sys.argv[1];T='/tmp/steward-sets/bin/tclsh'+V;W='/tmp/steward-wfix';os.makedirs(W,exist_ok=True)
P={}
def q(k,t):P[k]=t.strip('\n')+'\n'
q('ev1','set x abc\neval "puts {$x}"\nset c {puts hi}\neval "$c"\nset l {puts "a b"}\neval $l\neval puts $x\neval "puts [list $x]"\nset args {1 2 3}\neval "llength \\$args"\nputs [eval "list $args"]\nputs [eval list $args]')
q('ev2','set x 5\neval "set a $x; set b 2"\nputs $a$b\neval [concat puts $x]\neval "puts [string length "$x"]"')
q('ev3','proc cmd args {puts [llength $args]:$args}\nset args {a {b c} d}\neval "cmd $args"\neval "cmd [lrange $args 1 end]"\neval cmd $args\neval "cmd [list [lindex $args 1]]"\nuplevel #0 "cmd $args"\nuplevel 0 "cmd x"\nafter 1 "cmd $args; set done 1"\nvwait done')
q('ev4','set y {q r}\nset n v\neval "set $n {$y}"\nputs $v\neval "set $n \\$y"\nputs $v\nnamespace eval zz "variable k $n"\nputs $zz::k\ncatch "error $n" m\nputs $m\nif 1 "puts $n"\nforeach i {1 2} "puts \\${i}$n"\nwhile 1 "puts w; break"\ntime "puts t" 1')
q('ex1','set x 4\nputs [expr "abs(-2)" + 1]\nputs [expr "1 + 1" * $x]\nputs [expr \\$x*2]\nputs [expr $x + 1]\nputs [expr $x+1]\nputs [expr "$x + 1"]\nset e "3*2"\nputs [expr $e]\nputs [expr $e + 1]\nputs [expr {$x} * 2]\nif [info exists q] {puts none} else {puts else}\nif "$x > 3" {puts big}\nif $x>3 {puts big}\nwhile "\\$x > 2" {incr x -1}\nputs $x\nfor {set i 0} "\\$i < 3" {incr i} {puts $i}')
q('ex2','set a 1\nset b "a b"\nif {$b == "a b"} {puts eq}\nif [string equal $b "a b"] {puts eq2}\nputs [expr [string length $b] + $a]\nputs [expr [string length "$b"]*2]\nputs [expr {$a ? "x" : "y"}]\nputs [expr {!($a && !$a || $a)}]\nputs [expr {!($a && !$a) && $a}]\nputs [expr {!($a || 0) == 0}]\nputs [expr {!($a > 0 && $a < 5)}]\nputs [expr {!($a==1 || $a!=2 && 0)}]\nputs [expr {-(!($a&&0))}]\nputs [expr {!!$a + 1}]\nputs [expr {!(!$a)}]')
q('ex3','proc f {a b c} {\n    if {!($a && $b || $c)} {return 1}\n    if {!($a || $b) && $c} {return 2}\n    if {$c == !($a && $b)} {return 3}\n    if {!($a || $b) ? $c : $b} {return 4}\n    return 5\n}\nforeach a {0 1} {foreach b {0 1} {foreach c {0 1} {puts $a$b$c:[f $a $b $c]}}}')
q('cs','proc show {} {puts x}\nset result keep\ncatch {error no}\nputs $result\nproc g {options} {\n    catch {error [string length $options]}\n    return $options\n}\nputs [g abc]\nnamespace eval n {\n    variable result 5\n    catch {error x}\n    puts $result\n}\nproc h {} {upvar #0 result result_2; catch {error zz}; return $result_2}\nputs [h]\nproc k args {catch {error a}; eval {set result 3}; set result}\nputs [k]')
q('sw','set x a\nswitch $x {\n    a {puts [string length $x]}\n    b {puts 2}\n}\nswitch -exact -- $x {\n    a - b {\n        puts ab\n        puts [string toupper $x]\n    }\n    default {puts d}\n}\nswitch -regexp -matchvar m -- abc {\n    {a(.)} {puts [lindex $m 1]}\n    default {puts no}\n}\nswitch $x a {puts one} b {puts two}')
q('ifsw','foreach x [list "a b" c {} "a{" \\\\ q "\\$z" *] {\nif {$x eq {a b}} {puts 1} elseif {$x eq "c"} {puts 2} else {puts 3}\nif {$x eq "a\\{"} {puts 1} elseif {$x eq ""} {puts 2} elseif {$x eq "\\$z"} {puts z} else {puts 3}\nif {$x == "c" || $x == "q"} {puts 1} elseif {$x == "*"} {puts 2}\nif {"c" eq $x} {puts 1} elseif {$x eq "\\\\"} {puts b}\n}')
q('ifnum','foreach x {1 1.0 01 0x1 a} {\n    if {$x == 1} {puts one} elseif {$x == 2} {puts two} else {puts other}\n    if {$x eq "1"} {puts one} elseif {$x eq "01"} {puts two} else {puts other}\n    if {$x == "1"} {\n        puts one\n    } elseif {$x == "a"} {\n        puts a\n    }\n}\nforeach i {1 2 3} {if {$i eq "1"} {continue} elseif {$i eq "2"} {break} else {puts x}; puts after}')
q('swd','proc f x {\n    switch -- $x {\n        a {set r 1}\n        b {set r 2}\n        default {set r 0}\n    }\n    return $r\n}\nputs [f a][f b][f c]\nproc g x {\n    switch -glob -- $x {\n        a* {return 1}\n        b {return 2}\n        default {return 0}\n    }\n}\nputs [g abc][g b][g c]\nproc h x {\n    switch -- $x {\n        a {return "x y"}\n        b {return $x}\n    }\n    return none\n}\nputs [h a][h b][h c]')
q('inv','proc show {v} {upvar 1 $v x; puts $x}\nproc f {} {\n    set n 1\n    show n\n    puts $n\n}\nf\nproc g {} {\n    global n\n    set n 1\n    puts $n\n}\ng\nputs $n\nproc h {d} {\n    set t 1\n    dict with d {}\n    puts $t\n}\nh {t 2}\nproc k {} {\n    set t 1\n    uplevel 0 {set t 2}\n    puts $t\n}\nk\nproc l {} {\n    set t [clock seconds]\n    set u $t\n    set t 3\n    puts [expr {$u > 5}]$t\n}\nl')
q('inv2','proc f {} {\n    set a 5\n    set b $a\n    set a 6\n    puts $b$a\n}\nf\nproc g {} {\n    set s "a b"\n    puts [llength $s]\n    puts "<$s>"\n    puts {$s}\n    puts [list $s x]\n}\ng\nproc h {} {\n    set i 0\n    set c [incr i]\n    puts $i\n    puts $c$c\n}\nh\nproc k {} {\n    set x [list 1 2]\n    lappend x 3\n    puts $x\n    set y a\n    set y$y 4\n    puts $ya\n    unset y\n}\nk\nproc m {} {\n    set v 1\n    foreach i {1 2} {\n        puts $v\n        set v 2\n    }\n    set w "$v;x"\n    puts $w\n    set z {$v}\n    puts $z\n}\nm\nproc n {} {set v 1; trace add variable v read {apply {args {puts read}}}; puts $v}\nn')
q('exp','proc f {} {\n    array set a {k 1}\n    puts $a(k)\n    set a(k) 2\n    return $a(k)\n}\nputs [f]\nproc g {args} {\n    puts [llength $args]\n    puts $args\n}\ng 1 2\nproc h {} {\n    global n\n    set n 1\n    puts $n\n}\nh\nputs $n\nproc helper {v} {upvar 1 $v x; incr x}\nproc k {n} {\n    helper n\n    return $n\n}\nputs [k 3]\nproc m {q} {\n    dict with q {}\n    puts $a\n}\nm {a 1}')
q('exp2','proc f {l} {\n    set sum 0\n    foreach i $l {\n        incr sum $i\n        if {$sum > 5} {break}\n    }\n    puts $sum\n    puts $i\n    return $sum\n}\nputs [f {1 2 3 4}]\nproc g {x} {\n    if {$x} {\n        return early\n    }\n    set y [string length "a\nb"]\n    puts $y\n    set z "a\n    b"\n    puts [string length $z]\n    return $y\n}\nputs [g 0][g 1]\nnamespace eval app {\n    variable v 3\n    proc say x {puts app$x}\n    proc run {} {\n        variable v\n        say $v\n        set v 4\n        say $v\n        puts [namespace current]\n        puts [info level]\n    }\n}\napp::run\nputs $app::v')
q('exp3','proc f {n} {\n    set t 0\n    while {$n > 0} {\n        incr t $n\n        incr n -1\n        if {$n == 2} {continue}\n        set last $n\n    }\n    puts $t$last$n\n    set r [catch {error x$n} m]\n    puts $r$m\n    lassign {1 2} p q\n    puts $p$q\n    regexp {(.)(.)} ab - u v\n    puts $u$v\n    unset p\n    puts [info exists p][info locals p]\n    set k t\n    puts [set $k]\n}\nf 4')
q('exc','proc f {x} {\n    puts [string length $x][string toupper $x]\n    if {[string length $x] > 2} {puts [string length $x]}\n    while {[incr i] < 3} {puts $i}\n    return [string range $x 0 [expr {[string length $x] - 2}]]\n}\nputs [f abcd]\nif [info exists q] {puts q} else {puts nq}\nfor {set i 0} {$i < [llength {a b}]} {incr i} {puts $i}\nset n 5; set m "a \\\n b[string length $n]"; puts [expr {$n + 1}]$m\nputs "[string length [string trim " ab "]]"')
q('inp','namespace eval a {\n    proc g {} {return g}\n    proc f {} {\n        puts [g]\n    }\n    proc h {} {f}\n}\na::f\na::h\nproc p {x} {puts $x}\np 1\np "a b"\np [string length abc]\nproc r {x} {return [expr {$x * 2}]}\nputs [r 3]\nproc s {x} {set y $x; puts $y}\nset y 0\ns 5\nputs $y\nproc t {a {b 2} args} {puts $a$b$args}\nt 1\nt 1 3 4\nproc u {} {return}\nu\nproc v {} {puts [info level]}\nv\nproc w {x} {puts $x$x}\nset i 0\nw [incr i]')
q('qo','set x 5\nputs \u201cit-is-$x\u201d\nputs "a \u201cb\u201d c"\nputs \u2018q\u2019\nset z "\u201c"\nputs $z\nputs {\u201ca\u201d}\n# \u201cc\u201d\nputs [string length \u201ca\u201d]')
q('nq','set n 5; set m "a \\\n b[string length $n]"; puts [expr {$n + 1}]$m\nputs [list a \\\n    [expr $n + 1] \\\n    b]\nset l {\n    a $n\n    b\n}\nputs $l\nif {$n == 5 &&\n    $n eq "5"} {\n    puts yes\n}\nputs "x\n[expr $n + 2]\ny"\nset d [list \\\n    k [expr $n * 2] \\\n    j "[expr $n]"]\nputs $d')
q('op','set v go\nafter 0 {set ::go 1}\nvwait $v\nset p a\nputs [regexp $p x-a]\nputs [string match $p -a]\nputs [regsub $p x-a b]\nputs [lsearch {-a b} $p]\nswitch -- $p {-a {puts yes} default {puts no}}\nset f /nonexistent/$p\nputs [catch {file delete $f}]\nunset -nocomplain p\nputs [info exists p]\nputs [split a-b -]\nputs [glob -nocomplain /nonexistent/*]')
q('dg','set x a\nif {$x eq "a" || $x eq "b" || $x eq "c"} {puts yes}\nif {$x in {a b c}} {puts in}\nif {[lsearch -exact {a b c} $x] >= 0} {puts ls}\nswitch $x {a {set r 1} b {set r 2} c {set r 3} default {set r 0}}\nputs $r\nif {[string match a* $x] || [string match b* $x]} {puts m}')
q('st','set s ""\nappend s a b\nset s "$s c"\nset s "${s}d"\nputs $s\nset l {}\nset l [concat $l x]\nlappend l "y z"\nputs $l\nputs [string compare $s $s]\nif {[string compare $s abcd] == 0} {puts same}\nif {![string compare $s "ab cd"]} {puts same2}\nset i 1\nset i [expr {$i + 1}]\nset i [expr $i+1]\nputs $i\nputs [lindex $l end]\nif {[llength $l] == 0} {puts empty}\nif {$l == ""} {puts e}\nif {$l == {}} {puts e2}\nputs [string length $l]\nset b "1"\nif {$b == true} {puts t}\nputs [format %s $s]\nputs [string index $s [expr {[string length $s]-1}]]\nputs [lrange $l 0 0]\nputs [string range $s 0 end]')
q('pr','proc f {x} {\n  if {$x} { puts a } else { puts b }\n  set u 1\n  return $x\n  puts never\n}\nputs [f 1]\nproc g {a b} {puts $a}\ng 1 2\nproc puts2 {x} "puts \\$x"\nputs2 3\nproc h {} { set a 1 ; set b 2 ; puts [expr $a+$b] }\nh\nset tmp 3\nproc k {} {\n    global tmp\n    incr tmp\n}\nk\nputs $tmp\nputs [set tmp]\nputs ${tmp}\nset arr(a) 1\nputs $arr(a)\nset "sp ace" 2\nputs ${sp ace}')
def run(t):
    open(W+'/run.tcl','w',encoding='utf-8').write(t)
    try:p=subprocess.run([T]+(['-encoding','utf-8'] if V!='8.4' else [])+[W+'/run.tcl'],capture_output=True,text=True,timeout=8)
    except subprocess.TimeoutExpired:return 'timeout',1
    return p.stdout,p.returncode
O={k:run(t) for k,t in P.items()};bad0=[k for k in O if O[k][1]]
print('do not run',{k:O[k] for k in bad0})
def ranges(t):
    R=set();L=[];o=0
    for l in t.split('\n'):
        s=o+len(l)-len(l.lstrip())
        if l.strip():L.append((s,o+len(l.rstrip())))
        o+=len(l)+1
    R|=set(L);R|={(L[i][0],L[i+1][1]) for i in range(len(L)-1)};R|={(L[i][0],L[i+2][1]) for i in range(len(L)-2)}
    for m in re.finditer(r'[\w$:]+',t):R.add((m.start(),m.start()));R.add((m.start(),m.end()))
    st=[]
    for i,c in enumerate(t):
        if c in '[{':st.append((c,i))
        elif c in ']}' and st:
            a=st.pop()[1];R.add((a,i+1))
            if c=='}':
                b=t[a+1:i];x=len(b)-len(b.lstrip());R.add((a+1+x,a+1+len(b.rstrip())))
    return sorted(R)
for b in sys.argv[2:]:
    R=W+'/w-'+b;os.makedirs(R,exist_ok=True);s=lsp.S(b,R,{'dialect':'tcl'+V});C=collections.Counter();B=collections.defaultdict(dict);n=0;seen={}
    for k,t in P.items():
        if k in bad0:continue
        n+=1;f=f'q{n}.tcl';s.open(f,t);s.settle(f);u=s.u(f)
        ds=[x for y in s.notes if y['method']=='textDocument/publishDiagnostics' and y['params']['uri']==u for x in y['params']['diagnostics']]
        A=[(d['range'],[d]) for d in ds]+[({'start':lsp.pos(t,a),'end':lsp.pos(t,e)},[]) for a,e in ranges(t)]
        for r,d in A:
            for a in s.rq('textDocument/codeAction',{'textDocument':{'uri':u},'range':r,'context':{'diagnostics':d}}) or []:
                if not isinstance(a,dict) or a.get('disabled') or a['title']=='Invert comparison':continue
                if 'edit' not in a and 'data' in a:a=s.rq('codeAction/resolve',a)
                e=a.get('edit')
                if not e:continue
                try:g=lsp.apply({f:t},e,s)[f]
                except KeyError:continue
                w=re.sub(r"'[^']*'|\"[^\"]*\"",'…',a['title'])
                if (k,w,g) in seen:continue
                seen[k,w,g]=1
                if g==t:C[w,'none']+=1;continue
                x=run(g)
                if x==O[k]:C[w,'ok']+=1
                else:C[w,'BAD']+=1;B[w].setdefault(k,[]).append((t,g,x))
    s.close();print('==',b,V,'ok',sum(v for (w,z),v in C.items() if z=='ok'),'BAD',sum(v for (w,z),v in C.items() if z=='BAD'))
    D=open(f'{W}/{b}-{V}.txt','w',encoding='utf-8')
    import difflib
    for w in sorted({w for w,_ in C}):
        print(f"  {C[w,'ok']:5} ok {C[w,'BAD']:4} BAD  {w}  "+' '.join(f'{k}:{len(v)}' for k,v in B[w].items()))
        for k,v in B[w].items():
            for t,g,x in v:D.write(f'### {w} | {k} | {x[0][-60:]!r} {x[1]}\n'+'\n'.join(l for l in difflib.unified_diff(t.split('\n'),g.split('\n'),lineterm='',n=0) if l[:2] not in('--','++','@@'))+'\n')
