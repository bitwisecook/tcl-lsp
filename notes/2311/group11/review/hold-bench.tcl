set g 0
proc p {} {global g; incr g}
namespace eval ::bn {}
proc u {} {upvar #0 ::bn::v v; incr v}
set ::bn::v 0
proc loop {cmd n} {for {set i 0} {$i < $n} {incr i} {$cmd}}
loop p 2000
loop u 2000
puts "global [lindex [time {loop p 20000} 5] 0] upvar-ns [lindex [time {loop u 20000} 5] 0]"
