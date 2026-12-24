### try-ok
if {[info tclversion]>8.5} { proc p {} {try {set n 2; if {0} {puts x}} on ok {r} {puts <$r>}; return q}
puts [p] }
### try-ok2
proc p {} {
 try {
  set n 2
  if {$n > 5} {puts x}
 } on ok {r} {puts <$r>}
 return q
}
puts [p]
### try-setlast
proc p {} {
 try {
  puts a
  set n 2
 } on ok {r} {puts <$r>}
 return q
}
puts [p]
### catch-setlast
proc p {} {
 catch {
  puts a
  set n 2
 } r
 return <$r>
}
puts [p]
### if-setlast
proc p {c} {
 puts z
 if {$c} { set n 2 } else { set k 5 }
}
puts [p 1][p 0]
### switch-setlast
proc p {c} {
 puts z
 switch $c { 1 {set n 2} default { set k 5; set m $k } }
}
puts [p 1][p 0]
### lmap-set
if {[info tclversion]>8.5} { }
proc p {c} {
 set r [lmap x {1 2} {puts $c; set k 5}]
 return $r
}
puts [p 1]
### lmap-if
proc p {c} {
 set k 5
 lmap x {1 2} {set j 3; if {$k > 9} {puts u}}
}
puts <[p 1]>
### foreach-if
proc p {c} {
 set k 5
 foreach x {1 2} {set j 3; if {$k > 9} {puts u}}
}
puts <[p 1]>
### nested-true
proc p {} { set n 2; if {1} {if {0} {puts x}} }
puts <[p]>
### nested-true2
proc p {} { set n 2; if {1} {set k 7; if {0} {puts x}} }
puts <[p]>
### nested-switch
proc p {} { set n 2; switch $n {2 {if {0} {puts x}}} }
puts <[p]>
### switch-empty
proc p {} { set n 2; switch $n {2 {}} }
puts <[p]>
### switch-comment
proc p {} { set n 2; switch $n {2 {# foo
}}; }
puts <[p]>
### proc-in-if
proc p {} { set n 2; if {1} {proc q {} {set a 1}} }
puts <[p]>
### evalbody
proc p {} { set r [eval {set n 2; if {0} {puts x}}]; return <$r> }
puts <[p]>
### cmdsub
proc p {} { return <[set n 2; if {0} {puts x}]> }
puts <[p]>
### if-cmdsub
proc p {} { set x [if {0} {puts x}]; return <$x> }
puts <[p]>
### nseval
puts <[namespace eval foo {set n 2; if {0} {puts x}}]>
### nseval2
proc p {} {namespace eval foo {set n 2; if {0} {puts x}}}
puts <[p]>
### uplevel0
proc p {} {uplevel 0 {set n 2; if {0} {puts x}}}
puts <[p]>
### apply
puts <[apply {{} {set n 2; if {0} {puts x}}}]>
### oo
oo::class create C { method m {} {set n 2; if {$n > 4} {puts x}}
 method k {} {puts a; set z 3} 
 constructor {} {set q 3; if {$q > 5} {puts bad}} }
set c [C new]; puts <[$c m]><[$c k]>
### time
proc p {} {set k 3; time {set n 2; if {$k > 4} {puts x}}; if {$k > 4} {puts y}}
puts <[p]>
### after-if-comment
proc p {} {
  set n 2
  if {$n > 5} {puts x}
  # trailing
}
puts <[p]>
### while-last
proc p {} { set n 2; while {$n > 5} {incr n} }
puts <[p]>
### for-init
proc p {} { set n 2; for {set i 0} {$i > 5} {incr i} {puts u}; }
puts <[p]>
### for-init-nested
proc p {} { set n 2; for {set i 0; while {0} {puts q}} {$i < 1} {incr i} {puts u}; puts $i }
puts <[p]>
### if-else-dead
proc p {} { set n 2; if {$n > 5} {puts x} elseif {$n > 4} {puts y} else {} }
puts <[p]>
### if-else-dead2
proc p {} { set n 2; if {$n > 5} {puts x} else {set b 4} }
puts <[p]>
### if-true-setlast
proc p {} { puts q; if {1} {set b 4} }
puts <[p]>
### returncatch
proc p {} { set n 2; return [catch {if {0} {}} m]$m }
puts <[p]>
### finally
proc p {} { set n 2; try {set z 1} finally {if {0} {puts a}} }
puts <[p]>
### tryhandler
proc p {} { try {error x} on error {m} {puts $m; if {0} {puts a}} }
puts <[p]>
### tryhandler2
proc p {} { try {error x} on error {m} {puts $m; set zz 4} }
puts <[p]>
### tryonok-setdead
proc p {} { try {puts a; set zz 4} on ok {m} {puts $m; set zz 5}; return ok }
puts <[p]>
### toplevel
puts [eval {puts a; if {0} {puts b}}]
### top2
set n 2
if {$n > 5} {puts b}
### incrlast
proc p {} {set a 1; puts x; incr a}
puts <[p]>
### appendlast
proc p {} {set a 1; puts x; append a b}
puts <[p]>
### dead-expr-last
proc p {x} {set a $x; puts q; set b [expr {$a + 1}]}
puts <[p 3]>
### switchtrue-last
proc p {} {set s abc; switch -glob $s {a* {set k 1} default {set k 2}}}
puts <[p]>
### retsink
proc p {c} {set m "err"; if {$c} {return} else {puts $m}}
puts <[p 0]><[p 1]>
