package require tcltest
proc A {} {return 1}
proc B {} {return 2}
proc run {} {A; B; puts $absent}
run
