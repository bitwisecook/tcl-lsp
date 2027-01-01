proc st {n} {upvar 1 $n v; set v 1}
proc p {cmd} {
 catch {uplevel 0 [list $cmd b]}
 puts $b
}
p st
