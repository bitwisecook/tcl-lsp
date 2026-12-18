proc p {} {set a 2;puts [catch {expr {$a*3}} r]/$r};p
