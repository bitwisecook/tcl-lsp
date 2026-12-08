proc p {} {set م 2; puts [catch {expr {$م*3}} r]/$r}; p
