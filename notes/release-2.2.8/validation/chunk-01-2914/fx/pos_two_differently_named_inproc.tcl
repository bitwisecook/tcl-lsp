package require tcltest
proc A {args} {return a}
proc B {args} {return b}
proc run {} {A; B; puts $absent}
run
