proc t {label script} {
    set rc [catch {uplevel 1 $script} r]
    if {$rc} {puts "$label rc=$rc r=[list $r] ec=[list $::errorCode]"} else {puts "$label rc=0 r=[list $r]"}
}
for {set i 0} {$i < 6} {incr i} { set a(k$i) $i }
set s1 [array startsearch a]
set s2 [array startsearch a]
set s3 [array startsearch a]
puts [list $s1 $s2 $s3]
set r1 {}; set r2 {}; set r3 {}
lappend r1 [array nextelement a $s1]
lappend r1 [array nextelement a $s1]
lappend r2 [array nextelement a $s2]
t d2 {array donesearch a $s2}
while {[array anymore a $s1]} { lappend r1 [array nextelement a $s1] }
while {[array anymore a $s3]} { lappend r3 [array nextelement a $s3] }
puts "r1=[lsort $r1] r3=[lsort $r3] same=[expr {$r1 eq $r3}] names=[expr {$r1 eq [array names a]}]"
t after-d2 {array nextelement a $s2}
t s4 {array startsearch a}
t s5 {array startsearch a}
t d1 {array donesearch a $s1}
t d3 {array donesearch a $s3}
t s6 {array startsearch a}
