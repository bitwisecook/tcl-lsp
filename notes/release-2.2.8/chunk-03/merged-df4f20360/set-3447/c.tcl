proc p {c} { set a(x) 5; switch -glob $c { a* {array for {k v} a {puts $k$v}} default {puts none} } }
p abc; p b
