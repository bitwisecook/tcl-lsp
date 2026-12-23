proc x {} {return RAN}
proc p {} {
foreach i {1 2} { set c [catch {if {$i} break}]; puts "$i $c"; catch {if 1 {continue}} m; puts "<$m>" }
puts end
}
p

