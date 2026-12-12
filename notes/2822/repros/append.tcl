proc p {k} { set a(x) 1; set r [append a($k) y]; puts $r }
p x
