set A {a 1 b 2}
dict for {k v} $A {puts $k; lappend A q}
puts end:$A
