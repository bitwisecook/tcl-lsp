# Which scripts keep the line they were written on when another command runs
# them: those written in a command that the release evaluates directly.
# Every script differs, because Tcl shares equal ones it compiled.
if {[package vcompare [package present Tcl] 8.5] < 0} {puts "no info frame"; exit}
proc show {title} {
    puts "$title: [dict remove [p] file cmd]"
    proc p {} {info frame 0}
}
proc run {b} {uplevel 1 $b}
proc run0 {b} {uplevel 0 $b}
proc runs {b} {uplevel #0 $b}
proc rune {b} {eval $b}
proc runif {b} {if 1 $b}
proc runc {b} {catch $b}
proc runn {b} {namespace eval :: $b}
proc hold h {
 $h {
  proc p {} {info frame 0;# 1
}
 }
}
foreach r {run run0 runs rune runif runc runn} {
  hold $r
  show "$r hold"
}
run { 
 run { proc p {} {info frame 0;# 2
} } 
 show run
 run0 { proc p {} {info frame 0;# 3
} } 
 show run0
 runs { proc p {} {info frame 0;# 4
} } 
 show runs
 rune { proc p {} {info frame 0;# 5
} } 
 show rune
 runif { proc p {} {info frame 0;# 6
} } 
 show runif
 runc { proc p {} {info frame 0;# 7
} } 
 show runc
 runn { proc p {} {info frame 0;# 8
} } 
 show runn
}
eval {
 run { proc p {} {info frame 0;# 9
} } 
 show erun
 rune { proc p {} {info frame 0;# 10
} } 
 show erune
}
if 1 {
 run { proc p {} {info frame 0;# 11
} } 
 show irun
 rune { proc p {} {info frame 0;# 12
} } 
 show irune
 runn { proc p {} {info frame 0;# 13
} } 
 show irunn
}
namespace eval q {
 run { proc p {} {info frame 0;# 14
} } 
 show nrun
 rune { proc p {} {info frame 0;# 15
} } 
 show nrune
}
proc h1 {} {uplevel 1 { proc p {} {info frame 0;# 1
} }}
h1; show h1
proc h2 {} {uplevel 0 { proc p {} {info frame 0;# 2
} }}
h2; show h2
proc h3 {} {eval { proc p {} {info frame 0;# 3
} }}
h3; show h3
proc h4 {} {namespace eval :: { proc p {} {info frame 0;# 4
} }}
h4; show h4
proc h5 {} {if 1 { proc p {} {info frame 0;# 5
} }}
h5; show h5
uplevel 0 { proc p {} {info frame 0;# 6
} }
show t1
eval { proc p {} {info frame 0;# 7
} }
show t2
if 1 { eval { proc p {} {info frame 0;# 8
} }
show i1
 uplevel 0 { proc p {} {info frame 0;# 9
} }
show i2
 uplevel #0 { proc p {} {info frame 0;# 10
} }
show i3
 namespace eval :: { proc p {} {info frame 0;# 11
} }
show i4
 catch { proc p {} {info frame 0;# 12
} }
show i5
}
eval { eval { proc p {} {info frame 0;# 13
} }
show e1
 uplevel 0 { proc p {} {info frame 0;# 14
} }
show e2
 namespace eval :: { proc p {} {info frame 0;# 15
} }
show e3
 run { proc p {} {info frame 0;# 16
} }
show e4
}
foreach x 1 { run { proc p {} {info frame 0;# 17
} }
 show f1
 eval { proc p {} {info frame 0;# 18
} }
 show f2
}
while 1 { run { proc p {} {info frame 0;# 19
} }
 show w1
 rune { proc p {} {info frame 0;# 20
} }
 show w2
 break
}
for {set i 0} {$i<1} {incr i} { run { proc p {} {info frame 0;# 21
} }
 show o1 }
catch { run { proc p {} {info frame 0;# 22
} }
 show c1 }
switch a a { run { proc p {} {info frame 0;# 23
} }
 show s1 }
dict for {a b} {1 2} { run { proc p {} {info frame 0;# 24
} }
 show d1 }
time { run { proc p {} {info frame 0;# 25
} }
 show m1 }
set z [run { proc p {} {info frame 0;# 26
} }]
show sub
set z "[run { proc p {} {info frame 0;# 27
} }]"
show sub2
if {[run { proc p {} {info frame 0;# 28
} }] eq ""} {}
show cond
expr {[run { proc p {} {info frame 0;# 29
} }] eq ""}
show expr
