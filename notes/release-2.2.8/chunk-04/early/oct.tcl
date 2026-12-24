puts [string length [string repeat a 010]],[llength [lrepeat 010 a]]
proc p {} {list [string length [string repeat a 010]] [llength [lrepeat 010 a]]}
puts [p]
