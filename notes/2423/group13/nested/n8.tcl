proc ::tcl::dict::size {d} {puts HIJACK; return 7}
proc f {} {dict size {a 1}; return ok}
puts [f]
