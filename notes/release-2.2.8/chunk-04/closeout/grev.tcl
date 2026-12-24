### e1
proc f {p} {if {$p <= 0} {return $b}; set b [string length abcde]; puts x$b}
puts [catch {f 0} m]:$m; f 1
### e2
proc f {p} {set r [string length abc]; if {$p} {return $b}; set b 5; return $b$r}
puts [catch {f 1} m]:$m; puts [f 0]
### e3
proc f {p} {if {$p} {return $b}; set c [string length abcde]; set b [expr {$c+1}]; return $b}
puts [catch {f 1} m]:$m; puts [f 0]
### e4
proc f {p} {if 0 {return $b}; set b 5; if {$p} {return $b}; return x$b}
puts [f 1][f 0]
### n1
proc f {} {set {a\
b} 1; append {a\
b} 2; puts [set {a b}]}
f
### n2
proc f {} {set "a{b" 1; append "a{b" 2; puts [set "a{b"]; puts "}}}"}
f
### n3
proc f {} {set {a{x}b} 1; append {a{x}b} 2; puts [set {a{x}b}]}
f
### n4
proc f {} {set {a\
b} 1; lappend {a\
b} 2; puts [set {a b}]}
f
