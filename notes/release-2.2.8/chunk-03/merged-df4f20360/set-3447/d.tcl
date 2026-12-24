proc p {c} { set a(x) 5; if {$c} {array for {k v} a {puts $k$v}} else {puts none}; return ok }
puts [p 1][p 0]
