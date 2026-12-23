proc x {} {return RAN}
foreach i {1 2} { set c [catch {if {$i} break}]; puts "$i $c"; catch {if 1 {continue}} m; puts "<$m>" }
puts end
