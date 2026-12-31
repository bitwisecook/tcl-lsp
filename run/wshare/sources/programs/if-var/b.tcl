set cnt 3
if {[info commands go] eq ""} {source [file join [file dirname [info script]] h.tcl]}
setcnt
puts $cnt
