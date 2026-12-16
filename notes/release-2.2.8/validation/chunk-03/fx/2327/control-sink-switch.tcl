proc p {c} { set x [expr {$c == "q"}]; switch -- $c { a { puts "x=$x" } default { puts none } } }
foreach args {{a} {b}} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
