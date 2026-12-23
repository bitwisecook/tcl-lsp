proc x {} {return RAN}
proc p {} {
set x VAL
uplevel 0 [list append s {$x}]
puts <$s>
puts [eval [list set s {$x}]]
uplevel 0 [list append s {[x]}]
puts <$s>
puts [eval [list set s {[x]}]]
uplevel 0 [list append s {\n}]
puts <$s>
puts [eval [list set s {\n}]]
uplevel 0 [list append s {a$x [x]\t}]
puts <$s>
puts [eval [list set s {a$x [x]\t}]]
uplevel 0 [list append s \n]
puts <$s>
puts [eval [list set s \n]]
uplevel 0 [list append s a\tb]
puts <$s>
puts [eval [list set s a\tb]]
uplevel 0 [list append s "a\n$x"]
puts <$s>
puts [eval [list set s "a\n$x"]]
uplevel 0 [list append s "\$x"]
puts <$s>
puts [eval [list set s "\$x"]]
uplevel 0 [list append s \$x]
puts <$s>
puts [eval [list set s \$x]]
uplevel 0 [list append s \[x\]]
puts <$s>
puts [eval [list set s \[x\]]]
uplevel 0 [list append s $x]
puts <$s>
puts [eval [list set s $x]]
uplevel 0 [list append s [x]]
puts <$s>
puts [eval [list set s [x]]]
uplevel 0 [list append s a$x\n]
puts <$s>
puts [eval [list set s a$x\n]]
uplevel 0 [list append s { }]
puts <$s>
puts [eval [list set s { }]]
uplevel 0 [list append s ""]
puts <$s>
puts [eval [list set s ""]]
uplevel 0 [list append s {a\
  b}]
puts <$s>
puts [eval [list set s {a\
  b}]]
uplevel 0 [list append s "{$x}"]
puts <$s>
puts [eval [list set s "{$x}"]]
uplevel 0 [list append s \{]
puts <$s>
puts [eval [list set s \{]]
uplevel 0 [list append s {\{}]
puts <$s>
puts [eval [list set s {\{}]]
uplevel 0 [list append s \u0041]
puts <$s>
puts [eval [list set s \u0041]]
uplevel 0 [list append s {$x(1)}]
puts <$s>
puts [eval [list set s {$x(1)}]]
uplevel 0 [list append s ${x}]
puts <$s>
puts [eval [list set s ${x}]]
uplevel 0 [list append s {${x}}]
puts <$s>
puts [eval [list set s {${x}}]]
uplevel 0 [list append s \\]
puts <$s>
puts [eval [list set s \\]]
uplevel 0 [list append s {\\}]
puts <$s>
puts [eval [list set s {\\}]]
}
p

