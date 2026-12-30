# @@00318@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

set c {1 }
set b no
if {[info exists a]} {
::tcltest::test t-0 d -setup {
  switch $a {1 {proc f {x} {global b; set a 4; return [expr {(!07 ? int("x") : 3)}]}} default {unset n; return {[set b 5]}}}
  unset b
  set n {a b}
  append b [info exists b]
} -body {
  continue
} -cleanup {
  catch {set c [catch {expr {((true || {a}) % 3)}}]; namespace eval q {set c [expr {1}]; puts "Q:$a"}} b
  error "$a-$b"
} -returnCodes {ok error return} -match rec -result {}
}
catch {::tcltest::test in-1 d -body {set n [lindex {p q r} 0]; incr c } -match rec -result {}} r; puts "S:$r"
catch {
::tcltest::test t-1 d -setup {
  set b [f $c]
  set n [string toupper ab$c]
  for {set i 0} {$i < 2} {incr i} {expr $a; namespace eval q {set n $c}}
} -body {
  switch $n {1 {set b {[set b 5]}; return [join {a b} -]} default {for {set i 0} {$i < 2} {incr i} {set n [join {a b} -]}; if {((07 < 1) && (1.5 * 07))} {set a {1 }; set c [f $n]} else {lappend b [string toupper ab$c]; puts "R:[info exists b]"}}}
  set a 1.50
  set c [f $a]
} -cleanup {
  set c [expr {1}]
} -returnCodes 1 -match rec -result {}
}
catch {set b {1 }} r; puts "S:$r"
::tcltest::test t-2 d -constraints {} -body {
  set c [f $a]
} -match rec -result {}
catch {puts "P:$a"} r; puts "S:$r"
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
