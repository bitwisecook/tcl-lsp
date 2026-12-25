# #2255: `tcl_lexer::word_parts::decompose` scans an array index under the caller's substitution flags, where `Tcl_ParseVarName` always scans it with every kind [closed/completed]
set b k; set a(k) v; proc b {} {return k}; set a(\$b) lit; set {a([b])} raw
foreach o {-nocommands -novariables -nobackslashes} {foreach t {{$a([b])} {$a($b)} {$a(\x6b)} {[b]$b\x41$a([b])}} {puts "$o $t [catch {subst $o $t} m] $m"}}
puts [subst -nocommands -nobackslashes {$a([b])\n[b]$a(\x6b)}]
