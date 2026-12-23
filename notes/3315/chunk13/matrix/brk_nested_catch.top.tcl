proc x {} {return RAN}
foreach i {1 2} { set c [catch {catch {break} n} m]; puts "$i $c $m $n" }
puts end
