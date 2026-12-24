proc p {} { set k 1; puts [catch {array set k {a 1}} m]$m }
p
