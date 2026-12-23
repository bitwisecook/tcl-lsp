proc x {} {return RAN}
foreach i {1 2} { set c [catch {set z 1; break}]; puts "$i $c"; catch {set z 2; continue} q; puts "<$q>" }
puts end
