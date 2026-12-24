proc p {} {set n abc; if {[regsub b $n X n]} {puts $n}; puts $n}
puts [catch p r]$r
