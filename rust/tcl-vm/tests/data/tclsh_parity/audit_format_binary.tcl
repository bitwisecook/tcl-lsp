# #2999: the format %b conversion arrives in Tcl 8.6.
puts [catch {format {% b} 5} r]:$r
puts [catch {format {%#.30llb} 5} r]:$r
puts [catch {format {%b} 5} r]:$r
puts [catch {format {%#b} 5} r]:$r
