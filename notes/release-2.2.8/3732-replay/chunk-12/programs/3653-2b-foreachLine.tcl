set f [open y.txt w]; puts $f one; puts $f two; close $f
puts [catch {foreachLine l y.txt {puts $l}} m]:$m
