interp create a
puts [list [interp create {a x2}] [interp slaves a] [a eval {interp exists x2}]]
puts [list [interp eval {a x2} {set v 5}] [a eval {x2 eval {set v}}]]
puts [list [interp create [list {a b}]] [lsort [interp slaves]]]
puts [list [catch {interp create {a x2}} m] $m]
puts [list [catch {interp create {q r}} m] $m]
puts [list [interp create {a x2 y}] [a eval {x2 eval {interp slaves}}]]
puts [list [interp create -safe {a s}] [a eval {interp issafe s}]]
interp create -safe sp
puts [list [interp create {sp k}] [sp eval {interp issafe k}]]
puts [list [interp delete {a x2}] [interp slaves a]]
puts [list [catch {interp create "a \{"} m] $m]
