proc x {} {return RAN}
foreach i {1 2 3} { puts [list a [if {$i==2} break]]; puts $i }
puts end
