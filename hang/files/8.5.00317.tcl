# @@00317@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

::tcltest::test t-0 d -body {
  ::tcltest::test in-1 d -body {namespace eval q {incr n 2; set a [llength $n]}; if {2} {if {((true ne 1) ** (true < "x"))} {puts "Q:$c"} else {append b [lindex {p q r} 2]; puts "P:[info exists n]"}} else {puts "R:[expr {((0 < 3) eq (true == 07))}]"; unset -nocomplain c}} -match rec -result {}
  expr {$c}
  set c [expr $n+3]
  set c 08
} -match rec -result {}
catch {set a 2} r; puts "S:$r"
::tcltest::test t-1 d -constraints {} -setup {
  switch $c {1 {set n [join {a b} -]} default {set i 0; while {$i < 1} {set b [f $c]; unset n; incr i}; if {("x" % (true + true))} {unset b} else {lappend a 2; if {([set b] % (1.5 - 1))} {incr c $a; puts "P:[info exists c]"} else {set a [expr $b+1]}}}}
} -body {
  set c [join {a b} -]
} -cleanup {
  if {$a} {set n $b; catch {if {((07 eq 2) == ($a ** $b))} {set b [string toupper ab$n]} else {set n [expr "$n * 2"]; append b [string length $c]}} c} else {uplevel 0 {unset -nocomplain a; incr b $a}; set b [catch {expr {(("x" < 3) && ($n * [set a]))}}]}
  switch $a {1 {::tcltest::test in-1 d -body {unset -nocomplain c; set c [catch {expr $a}]} -match rec -result {}} default {set b $a}}
} -returnCodes 1 -match rec -result {}
proc g2 {} {
::tcltest::test t-2 d -setup {
  foreach n {1 2} {append a [string toupper ab$b]; set b [expr $n+1]}
  append a 1
} -body {
  if {($c && true)} {set i 0; while {$i < 1} {puts "Q:$c"; incr i}; lappend b [string length $b]} else {foreach n {1 2} {set b no}; uplevel 0 {append c [info exists c]; append b [expr $n+2]}}
  set b [lindex {p q r} 1]
  expr {(double(1.5) || 07)}
  set c [f $n]
} -cleanup {
  incr a 2
  if {(!2 eq "x")} {unset -nocomplain c; error {[set b 5]}} else {puts "Q:$c"}
  catch {set i 0; while {$i < 3} {set a [expr $c]; puts "Q:$n"; incr i}} n
  incr n 
} -returnCodes error -match rec -result {}
}
catch {g2}
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
