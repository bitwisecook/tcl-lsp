proc x {} {return RAN}
proc p {} {
set x VAL
set s Q
puts [list {$x} {$x}]
puts <$s>
set s Q
puts [list {[x]} {[x]}]
puts <$s>
set s Q
puts [list {\n} {\n}]
puts <$s>
set s Q
puts [list {a$x [x]\t} {a$x [x]\t}]
puts <$s>
set s Q
puts [list \n \n]
puts <$s>
set s Q
puts [list a\tb a\tb]
puts <$s>
set s Q
puts [list "a\n$x" "a\n$x"]
puts <$s>
set s Q
puts [list "\$x" "\$x"]
puts <$s>
set s Q
puts [list \$x \$x]
puts <$s>
set s Q
puts [list \[x\] \[x\]]
puts <$s>
set s Q
puts [list $x $x]
puts <$s>
set s Q
puts [list [x] [x]]
puts <$s>
set s Q
puts [list a$x\n a$x\n]
puts <$s>
set s Q
puts [list { } { }]
puts <$s>
set s Q
puts [list "" ""]
puts <$s>
set s Q
puts [list {a\
  b} {a\
  b}]
puts <$s>
set s Q
puts [list "{$x}" "{$x}"]
puts <$s>
set s Q
puts [list \{ \{]
puts <$s>
set s Q
puts [list {\{} {\{}]
puts <$s>
set s Q
puts [list \u0041 \u0041]
puts <$s>
set s Q
puts [list {$x(1)} {$x(1)}]
puts <$s>
set s Q
puts [list ${x} ${x}]
puts <$s>
set s Q
puts [list {${x}} {${x}}]
puts <$s>
set s Q
puts [list \\ \\]
puts <$s>
set s Q
puts [list {\\} {\\}]
puts <$s>
}
p

