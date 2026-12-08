array set x {a 1}
puts [list literal [catch {array for {k v} x {puts "  body $k=$v"}} r] $r]
set s for
puts [list dynamic [catch {array $s {k v} x {puts "  body $k=$v"}} r] $r]
puts [list eval [catch {eval {array for {k v} x {puts "  body $k=$v"}}} r] $r]
puts [list prefix [catch {array f {k v} x {}} r] $r]
