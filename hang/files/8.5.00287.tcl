# @@00287@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

::tcltest::test t-0 d -setup {
  switch $a {1 {catch {puts "R:[expr {07}]"} m} default {foreach b {1 2} {puts "Q:$b"; set a [expr {1}]}}}
  set i 0; while {$i < 2} {append a 07; puts "P:$b"; incr i}
  uplevel 0 {unset n; puts "R:$n"}
} -body {
  uplevel #0 {expr {$a}}
  puts "P:$c"
  catch {proc f {x} {global b; set c 4; return [expr {((2 || $x) + ($x % 3))}]}} n
  catch {set a [string toupper ab$b]; return [expr {($b / (1.5 == 0))}]} b
} -cleanup {
  if {3} {set c [expr $n+3]; trace add variable a write tr} else {puts "R:[info exists c]"; puts "P:[info exists b]"}
  expr $n + $c
  set b [string toupper ab$a]
} -match rec -result {}
catch {if {07} {if {((2 ne [set c]) eq 0)} {puts "Q:[info exists b]"} else {lappend b [info exists a]; unset -nocomplain c}; puts "R:[info exists n]"} else {puts "R:$b"; set c [llength $b]}} r; puts "S:$r"
::tcltest::test t-1 d -body {
  catch {set b {$a}; error [expr {(!$b % ($b < {a}))}]} c
  if {(("x" * [set n]) + int(true))} {incr a } else {uplevel #0 {if {(1.5 * (0 ne 3))} {set c 0; set a [join {a b} -]} else {append c [expr {"x"}]; unset b}; set b [join {a b} -]}}
  eval {puts "P:$a"; puts "P:$c"}
  set c [expr $n+3]
} -match rec -result {}
::tcltest::test t-2 d -body {
  return [f $a]
} -cleanup {
  eval {eval {if {((true && 07) * 3)} {puts "P:$b"; puts "P:[info exists b]"} else {puts "Q:[expr {1}]"; unset -nocomplain n}}}
  unset c
  set n [list $a 1]
  set b [info exists n]
} -returnCodes error -match rec -result {}
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
