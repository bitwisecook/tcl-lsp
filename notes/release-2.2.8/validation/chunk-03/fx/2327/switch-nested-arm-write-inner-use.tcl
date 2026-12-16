proc p {c d} { set x [expr {$c == "q"}]; switch -- $c { a { switch -- $d { p { set x 12; puts "x=$x" } default { puts "x=$x" } } } default { puts none } } }
foreach args {{a p} {a q} {b p}} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
