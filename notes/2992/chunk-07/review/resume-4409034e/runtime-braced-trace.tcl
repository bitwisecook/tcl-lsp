set n a
set k z
array set a {z 1 {$k} 2}
set idx(x) z
set reads {}
proc observe {base key op} {lappend ::reads [list $base $key $op]}
trace add variable a read observe
set values [list ${n}(z) ${a(z)} "p=${a($k)}" [subst {${a($k)}}] $a(${idx(x)})]
set result [list $values $reads]
puts $result
