### f1
proc p {f} {set l 7; foreachLine l /dev/null {puts $l}; puts $l; return $l}
puts [p x]
### f2
proc p {} {set l 7; foreachLine l /dev/null {set z 1}; return $l}
puts [p]
### f3
proc p {} {foreachLine l /dev/null {set z 1}; return $l}
puts [catch p m]$m
### f4
proc p {} {set z 0; foreachLine l /dev/null {set z 1}; return $z}
puts [p]
### f5
proc p {} {foreachLine l /dev/null {set z 1}; if {[info exists z]} {return yes}; return no}
puts [p]
