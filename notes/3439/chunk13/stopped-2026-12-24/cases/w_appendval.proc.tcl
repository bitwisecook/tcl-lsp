proc x {} {return RAN}
proc p {} {
set x VAL
set s Q
puts [append s {$x}]
puts <$s>
set s Q
puts [append s {[x]}]
puts <$s>
set s Q
puts [append s {\n}]
puts <$s>
set s Q
puts [append s {a$x [x]\t}]
puts <$s>
set s Q
puts [append s \n]
puts <$s>
set s Q
puts [append s a\tb]
puts <$s>
set s Q
puts [append s "a\n$x"]
puts <$s>
set s Q
puts [append s "\$x"]
puts <$s>
set s Q
puts [append s \$x]
puts <$s>
set s Q
puts [append s \[x\]]
puts <$s>
set s Q
puts [append s $x]
puts <$s>
set s Q
puts [append s [x]]
puts <$s>
set s Q
puts [append s a$x\n]
puts <$s>
set s Q
puts [append s { }]
puts <$s>
set s Q
puts [append s ""]
puts <$s>
set s Q
puts [append s {a\
  b}]
puts <$s>
set s Q
puts [append s "{$x}"]
puts <$s>
set s Q
puts [append s \{]
puts <$s>
set s Q
puts [append s {\{}]
puts <$s>
set s Q
puts [append s \u0041]
puts <$s>
set s Q
puts [append s {$x(1)}]
puts <$s>
set s Q
puts [append s ${x}]
puts <$s>
set s Q
puts [append s {${x}}]
puts <$s>
set s Q
puts [append s \\]
puts <$s>
set s Q
puts [append s {\\}]
puts <$s>
}
p

