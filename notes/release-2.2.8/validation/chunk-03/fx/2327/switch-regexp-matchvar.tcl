proc p {c} { set m old; switch -regexp -matchvar m -- $c { b+ { puts "m=$m" } default { puts "m=$m" } } }
foreach args {{abbc} {zzz}} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
