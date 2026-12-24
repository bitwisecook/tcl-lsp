proc p {} { set a(x) 5; set b(y) 6; puts [array for {k v} a {puts $k$v}]; catch {array for {k v} b {error $v}} m; puts $m }
p
