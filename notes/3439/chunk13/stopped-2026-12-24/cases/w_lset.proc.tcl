proc x {} {return RAN}
proc p {} {
set x VAL
set s {a b c}
lset s 1 {$x}
puts <$s>
puts [lset s 0 {$x}]
puts [lset s {$x}]
set s {a b c}
lset s 1 {[x]}
puts <$s>
puts [lset s 0 {[x]}]
puts [lset s {[x]}]
set s {a b c}
lset s 1 {\n}
puts <$s>
puts [lset s 0 {\n}]
puts [lset s {\n}]
set s {a b c}
lset s 1 {a$x [x]\t}
puts <$s>
puts [lset s 0 {a$x [x]\t}]
puts [lset s {a$x [x]\t}]
set s {a b c}
lset s 1 \n
puts <$s>
puts [lset s 0 \n]
puts [lset s \n]
set s {a b c}
lset s 1 a\tb
puts <$s>
puts [lset s 0 a\tb]
puts [lset s a\tb]
set s {a b c}
lset s 1 "a\n$x"
puts <$s>
puts [lset s 0 "a\n$x"]
puts [lset s "a\n$x"]
set s {a b c}
lset s 1 "\$x"
puts <$s>
puts [lset s 0 "\$x"]
puts [lset s "\$x"]
set s {a b c}
lset s 1 \$x
puts <$s>
puts [lset s 0 \$x]
puts [lset s \$x]
set s {a b c}
lset s 1 \[x\]
puts <$s>
puts [lset s 0 \[x\]]
puts [lset s \[x\]]
set s {a b c}
lset s 1 $x
puts <$s>
puts [lset s 0 $x]
puts [lset s $x]
set s {a b c}
lset s 1 [x]
puts <$s>
puts [lset s 0 [x]]
puts [lset s [x]]
set s {a b c}
lset s 1 a$x\n
puts <$s>
puts [lset s 0 a$x\n]
puts [lset s a$x\n]
set s {a b c}
lset s 1 { }
puts <$s>
puts [lset s 0 { }]
puts [lset s { }]
set s {a b c}
lset s 1 ""
puts <$s>
puts [lset s 0 ""]
puts [lset s ""]
set s {a b c}
lset s 1 {a\
  b}
puts <$s>
puts [lset s 0 {a\
  b}]
puts [lset s {a\
  b}]
set s {a b c}
lset s 1 "{$x}"
puts <$s>
puts [lset s 0 "{$x}"]
puts [lset s "{$x}"]
set s {a b c}
lset s 1 \{
puts <$s>
puts [lset s 0 \{]
puts [lset s \{]
set s {a b c}
lset s 1 {\{}
puts <$s>
puts [lset s 0 {\{}]
puts [lset s {\{}]
set s {a b c}
lset s 1 \u0041
puts <$s>
puts [lset s 0 \u0041]
puts [lset s \u0041]
set s {a b c}
lset s 1 {$x(1)}
puts <$s>
puts [lset s 0 {$x(1)}]
puts [lset s {$x(1)}]
set s {a b c}
lset s 1 ${x}
puts <$s>
puts [lset s 0 ${x}]
puts [lset s ${x}]
set s {a b c}
lset s 1 {${x}}
puts <$s>
puts [lset s 0 {${x}}]
puts [lset s {${x}}]
set s {a b c}
lset s 1 \\
puts <$s>
puts [lset s 0 \\]
puts [lset s \\]
set s {a b c}
lset s 1 {\\}
puts <$s>
puts [lset s 0 {\\}]
puts [lset s {\\}]
}
p

