### tail-if
proc p {} { set n 2; if {$n > 5} {puts x} }
proc q {} { set n 2; if {$n > 5} {puts x} else {} }
proc r {} { set n 2; if {$n < 5} {# nothing
} }
proc s {} { set n 2; if {$n < 5} {if {$n > 5} {puts x}} }
proc t {} { if {0} {puts x} }
proc u {} { set n 2; if {$n < 5} {set m 4; if {$n > 5} {puts x}} }
puts <[p]><[q]><[r]><[s]><[t]><[u]>
### tail-switch
proc p {} { set n 2; switch $n {5 {puts x}} }
proc q {} { set n 2; switch $n {2 {} 5 {puts x}} }
proc r {} { set n 2; switch $n {5 {puts x} default {}} }
puts <[p]><[q]><[r]>
### tail-loop
proc p {} { set n 2; while {0} {puts x} }
proc q {} { set n 2; for {set i 0} {0} {incr i} {puts x} }
proc r {} { set n 2; for {} {0} {} {puts x} }
proc s {} { for {set i 7} {0} {incr i} {puts x} }
puts <[p]><[q]><[r]><[s]>
### tail-catch
proc p {} { catch {set n 2; if {0} {puts x}} m; return $m }
proc q {} { catch {set n 2; while {0} {puts x}}; puts ok }
puts <[p]><[q]>
### tail-try
if {[info tclversion] > 8.5} {
proc p {} { try {set n 2; if {0} {puts x}} finally {set k 5; if {0} {puts z}} }
proc q {} { try {error a} on error {} {set n 2; if {0} {puts x}} }
proc l {} { lmap x {1 2} {set n 2; if {0} {puts x}} }
puts <[p]><[q]><[l]> }
### tail-set
proc p {} { set x 2; set n [expr {$x ? 116 : $n}] }
proc q {} { set x 2; set y $x }
proc r {} { set x 2; if {$x} {set y 5; set z 6} }
puts <[p]><[q]><[r]>
### comment-splice
proc p {} { if {1} {puts a; # note}; puts b }
p
if {1} {# c}; puts d
if {1} {puts e; # c
}; puts f
### dead1
proc p {b} { if {0 + $b} {puts $b}
 set a 1
 set b $a
 return ok }
puts [p 1]
### dead2
proc p {x} { set l {a b c}; set m {}; set k 3
 while {[llength $m] > 1 & $x != $k} {puts big}
 set m [lrange $l 0 1]
 return ok }
puts [p 5]
### dead3
proc p {} { set a 3
 if {2} { incr a } else { return no }
 return ok }
puts [catch {p} m]:$m
### dead4
proc p {b} { if {0 + $b} {puts $b}
 set z 1; set a $z; set c $a; set b $c
 return ok }
proc q {} { set b 1; set b 2; return ok }
puts [p 1][q]
### dead5
proc p {} { set a 3; if {1} { append a x; lappend a y; set q [info exists a] }; return ok }
puts [catch {p} m]:$m
### bare
proc p {} { foreach i {1 2} { set b 5; set b 1; if {$b eq ""} break; puts $i } }
proc q {} { set b 5; set b 1; if {$b eq ""} continue; return ok }
proc r {} { set b 5; set b 1; if {$b ne ""} {} else break
 return ok }
proc s {} { set b 5; set b 1; if {$b eq ""} \
  break
 return ok2 }
proc t {} { foreach i {1 2} { set b 5; set b 1; if {$b eq ""} "break"; if {$b eq ""} {break}; puts $i } }
p; puts [catch {q} m]:$m; puts [catch {r} m]:$m; puts [catch {s} m]:$m; t
