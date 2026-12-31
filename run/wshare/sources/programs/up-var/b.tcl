set cnt 3
uplevel #0 [list source [file join [file dirname [info script]] h.tcl]]
setcnt
puts $cnt
