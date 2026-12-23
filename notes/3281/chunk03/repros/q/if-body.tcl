proc p {} {set n abc; if {1 == [llength x]} {regsub b $n X n}; puts $n}
puts [catch p r]$r
