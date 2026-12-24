import sys,re,subprocess,os,tempfile
from concurrent.futures import ThreadPoolExecutor
def run(a):
    try:
        p=subprocess.run(a,capture_output=True,text=True,timeout=8,errors='replace',stdin=subprocess.DEVNULL)
        return p.stdout+(' ERR '+re.sub(r'\S*/\w\.tcl\S*','F',p.stderr.strip().split('\n')[0]) if p.returncode else '')
    except subprocess.TimeoutExpired:return 'TIMEOUT'
P={}
if not os.path.exists('iss'):
    os.mkdir('iss')
    for i in '3324 3330 3325 3326 3164 3351 3352 3374 3380'.split():
        b=subprocess.run(['gh','api',f'repos/bitwisecook/tcl-lsp/issues/{i}','--jq','.body'],capture_output=True,text=True).stdout.replace('\r','')
        for n,m in enumerate(re.findall(r'```tcl\n(.*?)\n```',b,re.S),1):open(f'iss/{i}.{n}','w').write(m)
for f in sorted(os.listdir('iss')):
    if f[:4] not in('3352',):P[f]=open('iss/'+f).read()
V={
'ret-codes':'proc a {} {return -code break}\nproc b {} {return -code return X}\nproc c {} {return -code error -errorinfo I -errorcode {A B} msg}\nproc r {} {b; return after}\nputs [catch a m]:$m\nputs [r]\nputs [catch c m]:$m:$::errorCode\nputs [string range $::errorInfo 0 0]\nforeach i {1 2} {puts $i; catch {a} z; puts z$z}',
'ret-opts':'proc p {} {return -level 0 -code ok v}\nputs [p]\nproc q {} {set c [catch {error boom} m o]; return -options $o $m}\nputs [catch q m]:$m',
'opts':'puts -nonewline a\nputs -nonewline stdout b\nputs {}\nputs [lsort -integer -decreasing {3 1 2}]\nputs [lsort -unique -dictionary {b a a10 a2 a}]\nputs [lsearch -exact {a* b} a*][lsearch -glob {ab b} a*][lsearch -regexp -all {ab b} b]\nputs [string equal -nocase -length 2 ABc abd][string compare -nocase A a]\nputs [regexp -nocase -inline -all {A} aAa]\nregsub -all -nocase A banana x r; puts $r\nputs [string match -nocase A* abc]\nputs [glob -nocomplain /nonexist/*]:\nputs [switch -exact -- a {a {expr 1} default {expr 2}}]\nputs [switch -glob -- ab {a* {expr 1} default {expr 2}}]\nputs [subst -nocommands {[a] $tcl_version}]',
'unset':'set y 1\nunset -nocomplain y zz\nputs [info exists y]\nset -- 3\nputs [set --]',
'ens':'puts [string length abc][string toupper abc][string first b abc][string last b abcb]\nputs [string is integer -strict 12][string is double 1.5][string is alpha -failindex f a1]$f\nputs [info commands puts][info exists q][llength [info globals zz*]]\nset d [dict create a 1 b 2]\ndict set d c 3; dict incr d a; dict append d b x; dict lappend d l 1\nputs [dict get $d a][dict keys $d][dict values $d][dict exists $d zz][dict size $d]\nputs [dict filter $d key a*]\nputs [clock format 0 -format %Y -gmt 1]\nputs [namespace qualifiers ::a::b][namespace tail ::a::b][namespace current]\nputs [file extension a.tcl][file rootname a.tcl][file tail /a/b][file dirname /a/b][file join a b]\narray set z {a 1 b 2}\nputs [array size z][lsort [array names z]][array exists z]\nputs [array get z a]',
'fconf':'fconfigure stdout -buffering line -translation lf -encoding utf-8\nputs [fconfigure stdout -buffering][fconfigure stdout -translation]\nputs [catch {fconfigure stdout -zork} m]',
'oo':'oo::class create A {\n variable v\n constructor {a} {set v $a}\n method getValue {} {return $v}\n method getVal {} {return s$v}\n method setValue {x} {set v $x; return [my getValue]}\n}\nset o [A new 3]\nputs [$o getValue][$o getVal][$o setValue 9]\n$o destroy\nputs [info object isa object $o]\noo::class create B {superclass A; method extra {} {next}; destructor {puts bye}}\nset b [B create bb 5]\nputs [bb getValue]\nputs [catch {bb extra} m]\nbb destroy',
'ensown':'namespace eval E {namespace export alpha alpine; namespace ensemble create; proc alpha {} {return 1}; proc alpine {} {return 2}}\nputs [E alpha][E alpine]\nnamespace eval F {namespace export getAll getOne; namespace ensemble create -prefixes 0; proc getAll {} {return 1}; proc getOne {} {return 2}}\nputs [F getAll][F getOne]',
'wrap':'proc puts2 {args} {if {[lindex $args 0] eq "-nonewline"} {return N}; return [llength $args]}\nputs [puts2 -nonewline x]\nproc lsort2 {opt l} {return $opt}\nputs [lsort2 -integer {1 2}]\nputs [list -nonewline -code -integer]\nset o -decreasing\nputs [lsort $o {1 2}]',
'alias-data':'set q {hello-world hello-world hello-world hello-world hello-world}\nputs $q\nputs [llength $q]\nset r {{long word here} {long word here} {long word here} {long word here}}\nputs [lindex $r 2]\nset s "abc def ghi abc def ghi abc def ghi abc def ghi"\nputs $s; puts $s\nputs "abc def ghi abc def ghi abc def ghi"\nputs "abc def ghi abc def ghi abc def ghi"',
'alias-esc':'puts "tab\\there tab\\there tab\\there tab\\there"\nputs "tab\\there tab\\there tab\\there tab\\there"\nputs "a\\$b a\\$b a\\$b a\\$b a\\$b"\nputs "a\\$b a\\$b a\\$b a\\$b a\\$b"\nputs "u\\u0041\\u0042 u\\u0041\\u0042 u\\u0041\\u0042"\nputs "u\\u0041\\u0042 u\\u0041\\u0042 u\\u0041\\u0042"\nputs "x{y x{y x{y x{y x{y x{y"\nputs "x{y x{y x{y x{y x{y x{y"',
'alias-proc':'proc p {} {puts "some long text here"; puts "some long text here"; puts "some long text here"; return "some long text here"}\nproc q {a b} {puts "some long text here $a"; puts "some long text here $b"}\nputs [p]\nq 1 2\nnamespace eval N {proc r {} {puts "some long text here"; puts "some long text here"}; r; variable a 5; puts $a}\nputs [info exists a][info exists b]',
'alias-regexp':'puts [regexp {^[a-z]+-[0-9]+$} ab-12][regexp {^[a-z]+-[0-9]+$} ab-1x][regexp {^[a-z]+-[0-9]+$} zz-9]\nputs [string map {hello-there bye hello-world moon} hello-world]\nputs [string map {hello-there bye hello-world moon} hello-there]\nforeach x {hello-world hello-world hello-there} {switch $x {hello-world {puts w} hello-there {puts t}}}\nputs [format %-20s| hello-world][format %-20s| hello-world][format %-20s| hello-world]',
'interp':'set i [interp create]\ninterp eval $i {puts "hello-world out there"; puts "hello-world out there"; puts "hello-world out there"}\n$i eval {puts "hello-world out there"; proc zed {} {return "hello-world out there"}; puts [zed]}\ninterp delete $i\nputs "hello-world out there"\nputs "hello-world out there"',
'global':'set counter_value 1\nproc p {} {global counter_value; incr counter_value; return $counter_value}\nproc q {} {global counter_value other_value; set other_value 3; incr counter_value $other_value}\nputs [p][q]$counter_value$other_value\nproc r {} {upvar #0 counter_value c; variable other_value; return $c$other_value}\nputs [r]',
'late':'proc p {} {set sum 0; set body {incr sum 1}; foreach q {1 2} $body; return $sum}\nputs [p]\nproc a {} {set total 1; set s {set total 5}; if 1 $s; return $total}\nputs [a]\nproc b {} {set total 1; eval {incr total}; eval incr total; eval [list incr total]; return $total}\nputs [b]\nproc c {} {set total 1; uplevel 0 {incr total}; return $total}\nputs [c]\nproc d {} {set total 1; catch {incr total} msg; return $total$msg}\nputs [d]\nproc e {} {set total 1; set cmd [list incr total]; $cmd}\nputs [catch e]',
'names':'proc p {} {set long 2; set n long; puts [set $n]; incr $n; puts $long; unset $n; puts [info exists long]}\np\nproc q {} {foreach nm {alpha beta} {set $nm 1}; puts $alpha$beta; set alpha 3; puts [set alpha]; puts [info exists alpha][lsort [info locals]]}\nq\nproc r {} {array set table {one 1 two 2}; foreach k [array names table] {incr table($k)}; set nm table; puts [set ${nm}(one)][set table(two)]}\nr',
'upv':'proc bump {name} {upvar 1 $name v; incr v}\nproc p {} {set counter 1; bump counter; bump counter; return $counter}\nputs [p]\nproc deep {} {upvar 1 counter c; return $c}\nproc q {} {set counter 7; return [deep]}\nputs [q]\nproc lv {} {uplevel 1 {set fresh 4}}\nproc r {} {lv; return $fresh}\nputs [r]',
'quoted':'proc p {} {set long 3; if 1 "puts \\$long"}\np\nproc q {} {set long 3; puts [expr "\\$long + 1"]; puts [subst {$long [set long]}]; foreach i {1 2} "incr long"; return $long}\nputs [q]\nproc w {} {set sum 0; while {$sum < 3} "incr sum"; for {set i 0} "\\$i < 2" "incr i" "incr sum \\$i"; return $sum}\nputs [w]',
'colon':'proc p {} {set {a:} 1; set aa 2; set ab 3; return ${a:}$aa$ab}\nputs [p]\nproc q {} {set x: 5; return "[set x:]"}\nputs [q]\nproc r {} {set value 5; return "$value: ${value}x $value(1"}\nputs [catch r]\nproc s {} {set value 5; return "$value: ${value}x"}\nputs [s]',
'trace':'proc cb {n i o} {upvar 1 $n v; puts "$n $v"}\nproc p {} {set watched 1; trace variable watched w cb; set watched 2; return}\nputs [catch p]\nproc l {} {lappend items a b; lset items 0 z; append text q; return $items$text}\nputs [l]',
'dictw':'proc p {} {set d [dict create alpha 1 beta 2]; dict with d {incr alpha; set gamma 3}; puts $alpha; return $d}\nputs [p]\nproc q {} {set d {x 1}; dict update d x var {incr var}; dict for {key val} $d {puts $key$val}; return $d}\nputs [q]\nproc l {} {lassign {1 2 3} first second; return $first$second}\nputs [l]',
'cont':'proc p {a b} {\n    if {$a \\\n        && $b} {return yes}\n    if {$a\\\n||\\\n$b} {return either}\n    return no\n}\nputs [p 1 1][p 1 0][p 0 0]\nputs [expr {1 + \\\n   2 * \\\n\t3}]\nputs [expr {"a \\\n   b" eq "a b"}]\nputs [expr {{a \\\n   b} eq "a b"}]\nset x [list a \\\n  b \\\n  c]\nputs $x\nwhile {[incr i] < 3 \\\n && 1} {puts $i}\nputs [expr {$i\\\n== 3 ? "y" : \\\n "n"}]\nputs [expr {[string length "a \\\n  b"] \\\n + 1}]',
'end':'set test a\nif {([regexp "\\\\\\[m " $test] &&\n  !([regexp -- {-} $test])) || 1} {puts yes}\nproc id x {return $x}\nif {"a[id "b  c"]" eq "ab  c"} {puts three}\nputs [expr {"[id "x ] y"]" eq "x \\] y"}]\nputs [expr {[id {]  }] eq "]  "}]\nputs [expr {[id \\]] eq "]" && [id "\\""] eq "\\""}]\nputs [expr {"[id [id "p  q"]]  r" eq "p  q  r"}]\nputs [expr {[string length "a\\]  b"] + [string length {[  ]}]}]\nputs [expr {"${test}  [id "}  {"]" eq "a  }  {"}]\narray set h {{k  1} v}\nputs [expr {$h(k  1) eq "v"}]',
'dollar':'proc lb args {return $args}\nproc m {} {expr {"[lb $"a b"]"}}\nputs [catch m r]$r\nproc n {} {expr {"[lb "a  b"] $ "}}\nputs [catch n r]$r\nputs [expr {"$" eq "\\$"}]\nputs [expr {"5$" eq {5$}}]',
'ops':'set a 5; set b 2\nputs [expr {$a - -$b}] ;# c\nputs [expr {$a in {5 6}}][expr {$a ni {5 6}}][expr {!$a || !$b}][expr {~ $a}]\nputs [expr {$a > 3 ? $b eq "2" ? "p q" : "r" : "s"}]\nputs [expr { $a<<1 | $b&3 ^ 1 }]\nputs [expr {max($a , $b) + int( 3.7 )}][expr {1e3 + .5}][expr {"x" ne "y"}]\nputs [expr {$a eq 5 and 1}]',
'comment':'# start\nset x {# not a comment\n  keep   me }\nputs $x ;# trailing\nproc p {} {\n  # c {brace}\n  set r "a  # b"\n  # more \\\n  still comment\n  return $r\n}\nputs [p]\nputs "a\n   b"\nswitch x {\n  a {puts a}\n  x - y {puts xy}\n}\nputs {a \\\n  b}',
}
P.update(V)
tiers={'def':[],'cmp':['--compact'],'agg':['--aggressive']}
def one(j):
    k,s,v,bins=j
    with tempfile.TemporaryDirectory(dir='.') as d:
        a=d+'/a.tcl';open(a,'w').write(s+'\n');w=run(['tclsh'+v,a]);out=[]
        for b in bins:
            for t,f in tiers.items():
                m=subprocess.run([b,'minify',*f,'--dialect','tcl'+v,a],capture_output=True,text=True).stdout
                q=d+'/b.tcl';open(q,'w').write(m);g=run(['tclsh'+v,q])
                ok=g==w or (' ERR ' in w and ' ERR ' in g and w.split(' ERR ')[0]==g.split(' ERR ')[0]);out.append((b,t,ok,g))
        return k,v,w,out
vs=os.environ.get('V','8.6').split();bins=sys.argv[1:]
R=list(ThreadPoolExecutor(4).map(one,[(k,s,v,bins) for v in vs for k,s in P.items()]))
for b in bins:
    x=[o for r in R for o in r[3] if o[0]==b];print(b,len(x),'runs; right',sum(o[2] for o in x))
for k,v,w,out in R:
    for b,t,ok,g in out:
        if b==bins[-1] and not ok:print('BAD',k,v,t,repr(w[-90:]),'|',repr(g[-110:]))
    if ' ERR ' in w and k in V and v>='8.6':print('NOTE',k,v,w[-80:])
