set e "a\x0b"; puts [list $e x]; puts [lindex [list $e] 0]; puts [string length [list $e]]:[string length [list a\x0c]]:[string length [list a\u00a0]]
