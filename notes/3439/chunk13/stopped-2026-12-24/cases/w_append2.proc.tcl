proc x {} {return RAN}
proc p {} {
set x VAL
set s Q
append s {$x} {$x}
puts <$s>
set s Q
append s {[x]} {[x]}
puts <$s>
set s Q
append s {\n} {\n}
puts <$s>
set s Q
append s {a$x [x]\t} {a$x [x]\t}
puts <$s>
set s Q
append s \n \n
puts <$s>
set s Q
append s a\tb a\tb
puts <$s>
set s Q
append s "a\n$x" "a\n$x"
puts <$s>
set s Q
append s "\$x" "\$x"
puts <$s>
set s Q
append s \$x \$x
puts <$s>
set s Q
append s \[x\] \[x\]
puts <$s>
set s Q
append s $x $x
puts <$s>
set s Q
append s [x] [x]
puts <$s>
set s Q
append s a$x\n a$x\n
puts <$s>
set s Q
append s { } { }
puts <$s>
set s Q
append s "" ""
puts <$s>
set s Q
append s {a\
  b} {a\
  b}
puts <$s>
set s Q
append s "{$x}" "{$x}"
puts <$s>
set s Q
append s \{ \{
puts <$s>
set s Q
append s {\{} {\{}
puts <$s>
set s Q
append s \u0041 \u0041
puts <$s>
set s Q
append s {$x(1)} {$x(1)}
puts <$s>
set s Q
append s ${x} ${x}
puts <$s>
set s Q
append s {${x}} {${x}}
puts <$s>
set s Q
append s \\ \\
puts <$s>
set s Q
append s {\\} {\\}
puts <$s>
}
p

