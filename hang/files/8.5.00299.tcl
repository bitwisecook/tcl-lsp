# @@00299@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

::tcltest::test t-0 d -setup {
  if {"x"} {puts "R:$n"} else {puts "R:[info exists b]"}
  set i 0; while {$i < 0} {catch {set c [expr "$c * 2"]} m; set n [catch {expr $a}]; incr i}
  set a [lindex {p q r} 0]
  proc f {x} {global b; set n 4; return [expr {1}]}
  ::tcltest::test in-1 d -body {::tcltest::test in-1 d -body {puts "Q:$c"; set b [expr {(1 ? (3 ** [set n]) : ("x" / "x"))}]} -match rec -result {}; set i 0; while {$i < 0} {incr b 2; incr i}} -match rec -result {}
} -body {
  set n "$a-$b"
} -match rec -result {}
catch {
::tcltest::test t-1 d -setup {
  set b [expr {!2}]
  if {((0 eq 1.5) ? ([set a] ne 1.5) : 2)} {if {$c} {set n [f $c]} else {unset -nocomplain c}; puts "R:[expr {!3}]"} else {for {set i 0} {$i < 2} {incr i} {set n [expr {({a} && ({a} + 3))}]}}
} -body {
  foreach n {1 2} {proc f {x} {global a; set n 4; return [expr {(0 ? "x" : (07 eq 0))}]}}
  expr {![set c]}
} -match rec -result {}
}
::tcltest::test t-2 d -body {
  uplevel 0 {for {set i 0} {$i < 2} {incr i} {lappend c [expr {{a}}]; incr n }}
  foreach b {1 2} {if {(({a} && 1.5) % (3 + true))} {set b [list $n 1]} else {set n [expr $n + $a]; puts "P:[info exists a]"}}
  set b $b
} -match rec -result {}
catch {unset -nocomplain n} r; puts "S:$r"
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
