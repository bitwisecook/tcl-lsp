proc p {k} { set a(x) 1; set r [lappend a($k) y]; puts $r }
p x
