proc p {c} { set x [expr {$c == "q"}]; switch -regexp -- $c { ^a { set x 21; puts "x=$x" } ^b { puts "x=$x" } default { puts none } } }
foreach args {{ab} {bb} {zz}} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
