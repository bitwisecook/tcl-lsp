proc p {} {set n {1 2}; lassign {*}[list $n] n; puts $n}
puts [catch p r]$r
