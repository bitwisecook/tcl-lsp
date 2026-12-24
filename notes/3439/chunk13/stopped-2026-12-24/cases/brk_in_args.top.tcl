proc x {} {return RAN}
foreach i {1 2} { puts a$i; puts [list a b [catch {break}] c] ; lappend r [catch {continue}] }
puts $r
