# Computed array-element names at top level.
set a(k) 40; set name a; set k k; set ref a(k)
puts [list elem [incr ${name}(k)] $a(k)]
puts [list elem2 [incr ${name}(k) -3] $a(k)]
set x [incr a($k)]; puts [list key $x $a(k)]
set x [incr $ref 3000000000]; puts [list whole $x $a(k)]
incr ${name}(k) 2; puts [list bare $a(k)]
puts [list missing [catch {incr ${name}(new)} r] $r [lsort [array names a]]]
set ref2 c(z)
puts [list newarr [catch {incr $ref2 4} r] $r [array exists c]]
