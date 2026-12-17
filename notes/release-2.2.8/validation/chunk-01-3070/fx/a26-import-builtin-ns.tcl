namespace eval n {catch {namespace import ::tcl::mathfunc::*}
puts "S1=[catch {format %b 5} v]|$v|[catch {namespace origin format} o]|$o"}
