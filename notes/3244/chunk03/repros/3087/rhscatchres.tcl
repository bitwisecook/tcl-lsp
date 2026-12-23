proc p {c} {set x $c; if {$c} {puts [catch {error q} c]; puts "x=$x"}}
p 1
p 0
p 3
