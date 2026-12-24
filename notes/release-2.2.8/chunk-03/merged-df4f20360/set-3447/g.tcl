proc p {} { set a 5; puts [catch {array for {k v} a {puts $k}} m]; puts $m }
p
