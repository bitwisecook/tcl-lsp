# #3512: `yield` in a sourced file
if {[info tclversion] < 8.6} {puts skipped; return}
set name /tmp/coroutine-parity-[expr {int(rand()*1e9)}]-[clock clicks]
set f [open $name w]
puts $f {lappend log [yield 1]
yield [list 2 $log]
error "in the file"}
close $f
proc body name {set log {}; source $name}
puts [coroutine c body $name]
puts [c a]
puts [catch {c b} m]:$m:[info commands c]
set f [open $name w]
puts $f {set x [yield first]; return "$x and more"}
close $f
proc outer name {list got [source $name]}
puts [coroutine c outer $name]
puts [c value]
file delete $name
