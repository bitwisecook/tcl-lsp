proc x {} {return RAN}
proc p {} {
set x VAL
set s {}
dict set s k {$x}
puts <$s>
puts [dict set s {$x} j]
dict set s a b {$x}
puts $s
set s {}
dict set s k {[x]}
puts <$s>
puts [dict set s {[x]} j]
dict set s a b {[x]}
puts $s
set s {}
dict set s k {\n}
puts <$s>
puts [dict set s {\n} j]
dict set s a b {\n}
puts $s
set s {}
dict set s k {a$x [x]\t}
puts <$s>
puts [dict set s {a$x [x]\t} j]
dict set s a b {a$x [x]\t}
puts $s
set s {}
dict set s k \n
puts <$s>
puts [dict set s \n j]
dict set s a b \n
puts $s
set s {}
dict set s k a\tb
puts <$s>
puts [dict set s a\tb j]
dict set s a b a\tb
puts $s
set s {}
dict set s k "a\n$x"
puts <$s>
puts [dict set s "a\n$x" j]
dict set s a b "a\n$x"
puts $s
set s {}
dict set s k "\$x"
puts <$s>
puts [dict set s "\$x" j]
dict set s a b "\$x"
puts $s
set s {}
dict set s k \$x
puts <$s>
puts [dict set s \$x j]
dict set s a b \$x
puts $s
set s {}
dict set s k \[x\]
puts <$s>
puts [dict set s \[x\] j]
dict set s a b \[x\]
puts $s
set s {}
dict set s k $x
puts <$s>
puts [dict set s $x j]
dict set s a b $x
puts $s
set s {}
dict set s k [x]
puts <$s>
puts [dict set s [x] j]
dict set s a b [x]
puts $s
set s {}
dict set s k a$x\n
puts <$s>
puts [dict set s a$x\n j]
dict set s a b a$x\n
puts $s
set s {}
dict set s k { }
puts <$s>
puts [dict set s { } j]
dict set s a b { }
puts $s
set s {}
dict set s k ""
puts <$s>
puts [dict set s "" j]
dict set s a b ""
puts $s
set s {}
dict set s k {a\
  b}
puts <$s>
puts [dict set s {a\
  b} j]
dict set s a b {a\
  b}
puts $s
set s {}
dict set s k "{$x}"
puts <$s>
puts [dict set s "{$x}" j]
dict set s a b "{$x}"
puts $s
set s {}
dict set s k \{
puts <$s>
puts [dict set s \{ j]
dict set s a b \{
puts $s
set s {}
dict set s k {\{}
puts <$s>
puts [dict set s {\{} j]
dict set s a b {\{}
puts $s
set s {}
dict set s k \u0041
puts <$s>
puts [dict set s \u0041 j]
dict set s a b \u0041
puts $s
set s {}
dict set s k {$x(1)}
puts <$s>
puts [dict set s {$x(1)} j]
dict set s a b {$x(1)}
puts $s
set s {}
dict set s k ${x}
puts <$s>
puts [dict set s ${x} j]
dict set s a b ${x}
puts $s
set s {}
dict set s k {${x}}
puts <$s>
puts [dict set s {${x}} j]
dict set s a b {${x}}
puts $s
set s {}
dict set s k \\
puts <$s>
puts [dict set s \\ j]
dict set s a b \\
puts $s
set s {}
dict set s k {\\}
puts <$s>
puts [dict set s {\\} j]
dict set s a b {\\}
puts $s
}
p

