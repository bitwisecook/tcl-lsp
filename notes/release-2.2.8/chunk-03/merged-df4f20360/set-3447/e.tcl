proc p {} { set a(x) 5; set n a; array for {k v} $n {puts $k$v} }
p
