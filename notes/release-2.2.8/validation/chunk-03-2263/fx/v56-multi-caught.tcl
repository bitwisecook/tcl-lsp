proc p {} { set a 1; set x 2; set b 3; puts [unset a x b]; puts [catch {expr {$a+$x+$b}} m]; puts $m }
p
