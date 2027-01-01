proc drop {} {unset -nocomplain ::b}
set b 1; drop
puts [expr {[info exists b] ? $b : 0}]
