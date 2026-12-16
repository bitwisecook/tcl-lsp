proc p {} { set a 1; set x 2; set b 3; puts [unset a x b]; puts [expr {$x + 1}] }
p
