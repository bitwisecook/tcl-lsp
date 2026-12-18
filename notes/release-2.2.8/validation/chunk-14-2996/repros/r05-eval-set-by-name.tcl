proc p {} {set vvv 3; return [eval {set vvv}]}
puts [p]
