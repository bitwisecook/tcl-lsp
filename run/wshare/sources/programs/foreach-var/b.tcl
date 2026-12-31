set cnt 3
foreach f {h} {source [file join [file dirname [info script]] $f.tcl]}
setcnt
puts $cnt
