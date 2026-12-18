puts "FXMARK 31_2415__ctl-output-only"
proc initialise {name} {upvar 1 $name v; set v 7}
proc output_only {} {
    if {[initialise out] == 7} {puts $out}
}
output_only
