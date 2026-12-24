proc x {} {return RAN}
foreach i {1 2 3} { set c [catch {break}]; puts "$i $c" }
puts end
