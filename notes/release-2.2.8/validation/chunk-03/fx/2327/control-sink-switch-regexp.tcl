proc p {c} { set x [expr {$c == "q"}]; switch -regexp -- $c { ^a { puts "x=$x" } default { puts none } } }
foreach args {{ab} {b}} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
