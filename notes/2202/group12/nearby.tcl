package provide p 1.3
puts [list a [catch {package require -exact p 1.2+x} r] $r]
puts [list b [catch {package require -exact p 1.3+x} r] $r]
