proc x {} {return RAN}
proc p {} {
foreach i {1 2} { puts a$i; puts [list a b [catch {break}] c] ; lappend r [catch {continue}] }
puts $r
}
p

