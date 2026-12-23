proc x {} {return RAN}
proc p {} {
set x VAL
set s Q
puts [lindex [list {$x} b] 0]; puts [llength {$x}]; puts [lindex {$x} 0]
puts <$s>
set s Q
puts [lindex [list {[x]} b] 0]; puts [llength {[x]}]; puts [lindex {[x]} 0]
puts <$s>
set s Q
puts [lindex [list {\n} b] 0]; puts [llength {\n}]; puts [lindex {\n} 0]
puts <$s>
set s Q
puts [lindex [list {a$x [x]\t} b] 0]; puts [llength {a$x [x]\t}]; puts [lindex {a$x [x]\t} 0]
puts <$s>
set s Q
puts [lindex [list \n b] 0]; puts [llength \n]; puts [lindex \n 0]
puts <$s>
set s Q
puts [lindex [list a\tb b] 0]; puts [llength a\tb]; puts [lindex a\tb 0]
puts <$s>
set s Q
puts [lindex [list "a\n$x" b] 0]; puts [llength "a\n$x"]; puts [lindex "a\n$x" 0]
puts <$s>
set s Q
puts [lindex [list "\$x" b] 0]; puts [llength "\$x"]; puts [lindex "\$x" 0]
puts <$s>
set s Q
puts [lindex [list \$x b] 0]; puts [llength \$x]; puts [lindex \$x 0]
puts <$s>
set s Q
puts [lindex [list \[x\] b] 0]; puts [llength \[x\]]; puts [lindex \[x\] 0]
puts <$s>
set s Q
puts [lindex [list $x b] 0]; puts [llength $x]; puts [lindex $x 0]
puts <$s>
set s Q
puts [lindex [list [x] b] 0]; puts [llength [x]]; puts [lindex [x] 0]
puts <$s>
set s Q
puts [lindex [list a$x\n b] 0]; puts [llength a$x\n]; puts [lindex a$x\n 0]
puts <$s>
set s Q
puts [lindex [list { } b] 0]; puts [llength { }]; puts [lindex { } 0]
puts <$s>
set s Q
puts [lindex [list "" b] 0]; puts [llength ""]; puts [lindex "" 0]
puts <$s>
set s Q
puts [lindex [list {a\
  b} b] 0]; puts [llength {a\
  b}]; puts [lindex {a\
  b} 0]
puts <$s>
set s Q
puts [lindex [list "{$x}" b] 0]; puts [llength "{$x}"]; puts [lindex "{$x}" 0]
puts <$s>
set s Q
puts [lindex [list \{ b] 0]; puts [llength \{]; puts [lindex \{ 0]
puts <$s>
set s Q
puts [lindex [list {\{} b] 0]; puts [llength {\{}]; puts [lindex {\{} 0]
puts <$s>
set s Q
puts [lindex [list \u0041 b] 0]; puts [llength \u0041]; puts [lindex \u0041 0]
puts <$s>
set s Q
puts [lindex [list {$x(1)} b] 0]; puts [llength {$x(1)}]; puts [lindex {$x(1)} 0]
puts <$s>
set s Q
puts [lindex [list ${x} b] 0]; puts [llength ${x}]; puts [lindex ${x} 0]
puts <$s>
set s Q
puts [lindex [list {${x}} b] 0]; puts [llength {${x}}]; puts [lindex {${x}} 0]
puts <$s>
set s Q
puts [lindex [list \\ b] 0]; puts [llength \\]; puts [lindex \\ 0]
puts <$s>
set s Q
puts [lindex [list {\\} b] 0]; puts [llength {\\}]; puts [lindex {\\} 0]
puts <$s>
}
p

