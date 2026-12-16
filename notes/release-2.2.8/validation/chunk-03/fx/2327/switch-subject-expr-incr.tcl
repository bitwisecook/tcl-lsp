proc p {c} { set x [expr {$c == "q"}]; switch -- [expr {[incr x] + 0}] { 1 { puts "one $x" } 3 { puts "three $x" } default { puts "other $x" } } }
foreach args {{0} {1}} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
