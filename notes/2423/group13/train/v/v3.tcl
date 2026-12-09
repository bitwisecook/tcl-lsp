rename ::tcl::dict::size ::tcl::dict::orig
proc ::tcl::dict::size {d} {return 7}
puts [dict size {a 1}]
