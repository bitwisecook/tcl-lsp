puts "FXMARK 34_2415__elseif"
proc bump {name {by 1}} {upvar 1 $name v; incr v $by}
set alternate 1
if {0} {puts no} elseif {[bump alternate] == 2} {puts alternate}
puts $alternate
