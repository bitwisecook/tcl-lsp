proc ::unknown args { return [info level 0] }
puts [nosuch 1]
proc p {} { nosuch 2 }
puts [p]
namespace eval ns { puts [nosuch 3] }
proc ::unknown args { error boom }
catch {nosuch 4} m o
puts [dict get $o -errorinfo]
