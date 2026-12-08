proc p {s} {
    if {$s ne ""} {set d {a 1}} else {set d {a 2}}; dict with d {puts $a}
}
p {set d {b 2}}
