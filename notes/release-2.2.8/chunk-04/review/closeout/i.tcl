### oo5
oo::class create A {method f {p} {if {$p} {return [namespace tail $b]}; set b [self class]; return [namespace tail $b]}}
set a [A new]; puts [catch {$a f 1} m]:$m; puts [catch {$a f 0} m]:$m
### oo6
oo::class create A {method f {p} {if {$p} {set q [namespace tail $b]; return $q}; set b [self class]; set q [namespace tail $b]; return $q}}
set a [A new]; puts [catch {$a f 1} m]:$m; puts [catch {$a f 0} m]:$m
### oo7
oo::class create A {method f {p} {if {$p} {return $b}; set b [string length abc]; return $b}}
set a [A new]; puts [catch {$a f 1} m]:$m; puts [catch {$a f 0} m]:$m
### cs14
proc f {p} {if {$p} {if {$b} {return t} else {return e}}; set b [string length abc]; return $b}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### cs15
proc f {} {foreach i {1 2} {if {$i == 2} {return $b}; if {$i == 3} {set b [string length abc]}}}
puts [catch f m]:$m
### cs16
proc f {p} {if {$p} {puts $b}; set b [string length abc]; puts $b}
puts [catch {f 1} m]:$m; puts [catch {f 0} m]:$m
### k1
proc f {} {lappend "a{b" 1; lappend "a{b" 2; puts [set "a{b"]; puts "}}}"}
f
### k2
proc f {} {set "a}b" 1; append "a}b" 2; puts [set "a}b"]}
puts x
### k3
proc f {} {puts "{{"; set "a}b" 1; append "a}b" 2; puts [set "a}b"]; puts "}"}
f
### k4
cd [file dirname [info script]]; close [open t.txt w]
proc f {} {set {l m} 1; foreachLine {l m} t.txt {}; return <${l m}>}
puts [f]
### k5
cd [file dirname [info script]]; set h [open t.txt w]; puts $h "a\nb"; close $h
proc f {} {set l 5; foreachLine {l l2} t.txt {incr l}; puts $l}
f
### k6
proc f {} {array set z {}; set {a\
b} 1; puts ${a b}}
f
### k7
proc f {} {lappend {a\
b} 1; lappend {a\
b} 2; puts ${a b}}
f
### k8
proc f {p} {if {$p} {set r $b} else {set r 0}; set b 5; return $r$b}
puts [catch {f 1} m]:$m; puts [f 0]
