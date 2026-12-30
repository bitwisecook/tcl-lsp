# A trace steps through a recursive command once, however deep the call is.
proc T args {puts "T $args"}
proc U args {puts "U $args"}
proc down n {if {$n} {down [expr {$n - 1}]}}
trace add execution down {enterstep leavestep} T
down 2
trace add execution down {enter leave enterstep leavestep} U
down 1
trace remove execution down {enterstep leavestep} T
down 1
proc again {} {down 0; down 0}
trace add execution again enterstep T
again
