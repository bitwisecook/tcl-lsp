# The handler of an unknown command is found before any trace sees the command.
proc T args {puts "T $args"}
proc unknown args {return "unknown $args"}
proc body x {nosuch $x; nosuch a b}
proc gone x {nosuch $x}
trace add execution body {enterstep leavestep} T
puts [body 1]
trace remove execution body {enterstep leavestep} T
trace add execution unknown {enter leave} T
# 8.4 passes over the trace where the calling body is compiled.
if {[info tclversion] > 8.4} {puts [body 2]}
puts [eval nosuch 3]
puts [lsort -command nosuch a]
trace remove execution unknown {enter leave} T
rename unknown {}
trace add execution gone {enterstep leavestep} T
puts [catch {gone 1} m]
puts $m
