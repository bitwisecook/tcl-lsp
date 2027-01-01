# #3537: `tcl_precision` sets how a double is written, until Tcl 9.0.
set one 1.0
foreach digits {5 17 0 12 1} {
    catch {set tcl_precision $digits}
    puts "$digits [expr {$one/3}] [expr {$one*7.5e20}] [expr {$one*4}]"
}
puts [catch {set tcl_precision 18} m]:$m
puts [catch {set tcl_precision x} m]:$m
puts $tcl_precision
