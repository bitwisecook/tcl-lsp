proc p {} {puts [subst -nocommands {[set i 7]}]; puts $i}
p
