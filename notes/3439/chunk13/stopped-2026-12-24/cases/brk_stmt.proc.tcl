proc x {} {return RAN}
proc p {} {
foreach i {1 2 3} { catch {break}; puts $i }
puts end
}
p

