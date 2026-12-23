proc x {} {return RAN}
foreach i {1 2 3} { catch {break}; puts $i }
puts end
