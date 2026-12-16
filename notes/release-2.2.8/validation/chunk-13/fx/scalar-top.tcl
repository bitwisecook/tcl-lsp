# Computed scalar names at top level (non-proc compiled script).
set n 40; set nm n
puts [list ret [incr $nm]]
set x [incr $nm]; puts [list setx $x $n]
set x [incr $nm 2]; puts [list setx2 $x $n]
set x [incr $nm -50]; puts [list setneg $x $n]
set x [incr $nm 3000000000]; puts [list setwide $x $n]
set x [incr $nm 1000]; puts [list setbig $x $n]
incr $nm; puts [list bare $n]
incr $nm -4; puts [list bare2 $n]
set amt 11
puts [list dynamt [incr $nm $amt] $n]
puts [list quoted [incr "$nm"] $n]
set calls {}
proc nm {} {lappend ::calls name; return n}
proc amt {} {lappend ::calls amount; return 2}
puts [list counted [incr [nm] [amt]] $calls $n]
puts [list fresh [catch {incr $undefined} r] $r]
set nm2 brandnew
puts [list create [catch {incr $nm2} r] $r]
