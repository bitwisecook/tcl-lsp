from h import *
H='proc p {v names l i ns} {\n%s\nputs $n\n}\n'
T='''foreach a($i) $l {}
foreach {a($i) b} $l {}
foreach "a($i) b" $l {}
foreach ${ns}::x $l {}
foreach ${v}x $l {}
foreach pre$v $l {}
foreach a [foreach $v 1 {}] {}
foreach a $l b(x) $l {}
foreach {} $l {}
foreach {*}$l {puts 1}
foreach a $l {*}$l {puts 1}
foreach a {*}$l {puts 1}
foreach a $l $names
foreach a $l $names {} b
puts [foreach a($i) $l {}]
lmap a($i) $l {}
puts [lmap {a b} $l c $l {}]
dict for {a b} [dict filter $l key $v] {}
dict filter $l key $v
dict filter $l script {k w} {expr 1}
puts [dict filter $l script {k w} {expr 1}]
set z [dict filter $l script {k w} {expr {$k > 1}}]
dict filter $l script $names {expr 1}
dict filter $l s$v a b
dict filter $l $v a b
dict filter $l value a* $v
dict map {a b} $l {}
dict map {a b} [dict get $l $v] {}
dict for {a($i) b} $l {}
dict for "a($i) b" $l {}
try {error a} on error {a($i) b} {}
try {error a} on error a($i) {}
try {error $v} on error {m o} {}
try {error $v} trap $l {m o} {}
try {error $v} trap [list $v] {m o} {}
try {error $v} on $v {m o} {}
try {$v} finally {puts $l}
try $v on error {m o} {}
try {error a} on error {m o} $v
try {error a} on error $v $l
catch {error $v} m
catch {error $v} m o
catch {error $v} $v
catch {error $v} m $v
catch $v m
unset $v
unset -nocomplain $v
unset -nocomplain a($i)
unset a($i)
unset ${ns}::x
catch {unset $v}
catch {unset a($i)}
upvar $v m
upvar 1 $v m
upvar $i $v m
upvar 2 $v m
upvar #0 $v m
upvar \\#0 $v m
upvar #1 $v m
upvar #$i $v m
upvar 0 $v m
upvar 0 a($i) m
upvar 0 ${ns}::x m
upvar 0 ::$v m
upvar 0 ::ns::$v m
upvar 0 ${ns}($v) m
upvar 1 a m b k
upvar $i a m
upvar $v a($i) k
upvar 0 a m $v k
upvar 1 $v m $names k
upvar #0 ${ns}::$v m
upvar #0 [namespace current]::$v m
upvar 0 [namespace current]::$v m
namespace upvar $ns $v m
namespace upvar $ns x m
global $v
variable $v
variable ${ns}::$v
puts [catch {upvar 0 [namespace current]::$v m}]
puts [catch {upvar 1 $v m}]
puts [catch {set a($i) 1}]
puts [catch {foreach a $l {puts $v}}]
puts [catch {expr {$v + $i}}]
puts [catch {lindex $v 0} m]
puts [if {$v} {set k $l}]
puts [string map $l $v]
puts [lsort -command $v $l]
puts [catch {eval $v}]
puts [catch {uplevel 1 $v}]
puts [catch {uplevel 1 {set $v 1}}]
puts [catch {uplevel 1 [list set $v 1]}]
puts [catch {namespace eval $ns {set $v 1}}]
puts [catch {namespace eval $ns [list set $v 1]}]
puts [apply {{v} {set $v 1}} n]
puts [apply {{v} {foreach $v 1 {}}} n]
apply {{v} {foreach $v 1 {}}} n
after 0 {foreach $v 1 {}}
after 0 [list foreach $v 1 {}]
puts [after 0 {set $v 1}]
trace add variable $v write foo
bind . <1> {set $v 1}
puts [regexp $v $l m]
puts [regsub -all $v $l $i]
puts [interp eval $v {set $l 1}]
puts [uplevel #0 {set $v 1}]
uplevel #0 {set $v 1}
uplevel 1 {foreach $v 1 {}}
puts [thread::send $v {set $l 1}]
puts [$v method {set $l 1}]
array for {a b} $v {}
array for $v l {}
foreachLine $v file {}
foreachLine a $v {}
puts [foreachLine a $v {}]
puts [time {puts $v}]
puts [catch {array set $v {}}]
puts [oo::define $v {method m {} {set $l 1}}]
proc q {v} {foreach $v {1 2} {}}
namespace eval foo {proc q {v} {foreach $v {1 2} {}}}'''.split('\n')
import sys
ver='8.6'
def go(t):
    r=[]
    for tag,s in (('W210',H%t),('dead','proc p {v names l i ns} {\nset n 41\n%s\nset n 5\nset u 3\nputs $n\n}\n'%t),('fold','proc p {v names l i ns} {\nset n 41\n%s\nputs $n\n}\n'%t),('topW',"set v x; set names x; set l {}; set i 0; set ns {}\n%s\nputs $n\n"%t),('topfold',"set v x; set names x; set l {}; set i 0; set ns {}\nset n 41\n%s\nputs $n\n"%t)):
        f=D+hashlib.md5((s+tag).encode()).hexdigest()+'.tcl'; open(f,'w').write(s)
        for b in ('j1','k6'):
            r.append(('T' if 'fold' in tag and 'puts 41' in opt(b,ver,f)[1] else '') if 'fold' in tag else ','.join(c[0]+c[1][:0] for c in diags(b,ver,f)))
    return t,r
with ThreadPoolExecutor(6) as ex:
    for t,r in ex.map(go,T):
        c=[f'{n}:{r[2*i]or "-"}->{r[2*i+1]or "-"}' for i,n in enumerate(['W210','dead','fold','topW','topfold']) if r[2*i]!=r[2*i+1]]
        print(t,'|',' '.join(c) if c else 'same '+str(r[::2]))
