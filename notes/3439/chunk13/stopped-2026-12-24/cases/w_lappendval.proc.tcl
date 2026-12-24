proc x {} {return RAN}
proc p {} {
set x VAL
set s Q
puts [lappend s {$x}]
puts <$s>
set s Q
puts [lappend s {[x]}]
puts <$s>
set s Q
puts [lappend s {\n}]
puts <$s>
set s Q
puts [lappend s {a$x [x]\t}]
puts <$s>
set s Q
puts [lappend s \n]
puts <$s>
set s Q
puts [lappend s a\tb]
puts <$s>
set s Q
puts [lappend s "a\n$x"]
puts <$s>
set s Q
puts [lappend s "\$x"]
puts <$s>
set s Q
puts [lappend s \$x]
puts <$s>
set s Q
puts [lappend s \[x\]]
puts <$s>
set s Q
puts [lappend s $x]
puts <$s>
set s Q
puts [lappend s [x]]
puts <$s>
set s Q
puts [lappend s a$x\n]
puts <$s>
set s Q
puts [lappend s { }]
puts <$s>
set s Q
puts [lappend s ""]
puts <$s>
set s Q
puts [lappend s {a\
  b}]
puts <$s>
set s Q
puts [lappend s "{$x}"]
puts <$s>
set s Q
puts [lappend s \{]
puts <$s>
set s Q
puts [lappend s {\{}]
puts <$s>
set s Q
puts [lappend s \u0041]
puts <$s>
set s Q
puts [lappend s {$x(1)}]
puts <$s>
set s Q
puts [lappend s ${x}]
puts <$s>
set s Q
puts [lappend s {${x}}]
puts <$s>
set s Q
puts [lappend s \\]
puts <$s>
set s Q
puts [lappend s {\\}]
puts <$s>
}
p

