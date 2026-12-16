proc p {c d} { set x [expr {$c == "q"}]; switch -regexp -- $c { ^a { switch -regexp -- $d { ^p { set x 22 } default { } }; puts "x=$x" } default { puts none } } }
foreach args {{ab pq} {ab zz} {zz pq}} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
