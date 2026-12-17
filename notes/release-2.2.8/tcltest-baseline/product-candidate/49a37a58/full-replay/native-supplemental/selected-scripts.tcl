package require tcltest
set caller 1
::tcltest::test setup-1 {} -setup "set prepared 1" -body {
    list $caller $prepared [info exists notSet]
} -result {1 1 0}
::tcltest::test duplicate-1 {} -body {list $ignored} -body {
    list [expr {0 && $shortCircuited}] {$data}
} -result {0 {$data}}
::tcltest::test missing-1 {} -body {expr {$missing}} -result 0
::tcltest::test quoted-1 {} -body {expr {"$quotedOperand"}} -result 0
::tcltest::test array-1 {} -body {set a(k) 1; puts $a($arrayKey)} -result 0
::tcltest::test eager-1 {} -body {set target 1} -result "$target"
