proc initialise {name} {upvar 1 $name v; set v 7}
proc output_only {} {
    if {[initialise out] == 7} {puts $out}
}
output_only
