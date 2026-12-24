# #3537: `tcl_precision` sets how a double is written, until Tcl 9.0.
foreach digits {5 17 0 12 1} {
    set tcl_precision $digits
    puts "$digits [expr {1/3.0}] [expr {2.5e20*3}] [expr {1.0*4}]"
}
puts [catch {set tcl_precision 18} m]:$m
puts [catch {set tcl_precision x} m]:$m
puts $tcl_precision
