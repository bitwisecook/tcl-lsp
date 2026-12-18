proc p {} {set a: 5; puts [catch {expr {$a:+1}} r]/$r; puts [list $a:]}; p
