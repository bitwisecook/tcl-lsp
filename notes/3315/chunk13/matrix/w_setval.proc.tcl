proc x {} {return RAN}
proc p {} {
set x VAL
set s Q
puts [set s {$x}]
puts <$s>
set s Q
puts [set s {[x]}]
puts <$s>
set s Q
puts [set s {\n}]
puts <$s>
set s Q
puts [set s {a$x [x]\t}]
puts <$s>
set s Q
puts [set s \n]
puts <$s>
set s Q
puts [set s a\tb]
puts <$s>
set s Q
puts [set s "a\n$x"]
puts <$s>
set s Q
puts [set s "\$x"]
puts <$s>
set s Q
puts [set s \$x]
puts <$s>
set s Q
puts [set s \[x\]]
puts <$s>
set s Q
puts [set s $x]
puts <$s>
set s Q
puts [set s [x]]
puts <$s>
set s Q
puts [set s a$x\n]
puts <$s>
set s Q
puts [set s { }]
puts <$s>
set s Q
puts [set s ""]
puts <$s>
set s Q
puts [set s {a\
  b}]
puts <$s>
set s Q
puts [set s "{$x}"]
puts <$s>
set s Q
puts [set s \{]
puts <$s>
set s Q
puts [set s {\{}]
puts <$s>
set s Q
puts [set s \u0041]
puts <$s>
set s Q
puts [set s {$x(1)}]
puts <$s>
set s Q
puts [set s ${x}]
puts <$s>
set s Q
puts [set s {${x}}]
puts <$s>
set s Q
puts [set s \\]
puts <$s>
set s Q
puts [set s {\\}]
puts <$s>
}
p

