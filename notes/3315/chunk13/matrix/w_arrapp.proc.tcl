proc x {} {return RAN}
proc p {} {
set x VAL
set a(k) Q
append a(k) {$x}
puts <$a(k)>
lappend a(k) {$x}
puts <$a(k)>
set a(k) {$x}
puts <$a(k)>
set a(k) Q
append a(k) {[x]}
puts <$a(k)>
lappend a(k) {[x]}
puts <$a(k)>
set a(k) {[x]}
puts <$a(k)>
set a(k) Q
append a(k) {\n}
puts <$a(k)>
lappend a(k) {\n}
puts <$a(k)>
set a(k) {\n}
puts <$a(k)>
set a(k) Q
append a(k) {a$x [x]\t}
puts <$a(k)>
lappend a(k) {a$x [x]\t}
puts <$a(k)>
set a(k) {a$x [x]\t}
puts <$a(k)>
set a(k) Q
append a(k) \n
puts <$a(k)>
lappend a(k) \n
puts <$a(k)>
set a(k) \n
puts <$a(k)>
set a(k) Q
append a(k) a\tb
puts <$a(k)>
lappend a(k) a\tb
puts <$a(k)>
set a(k) a\tb
puts <$a(k)>
set a(k) Q
append a(k) "a\n$x"
puts <$a(k)>
lappend a(k) "a\n$x"
puts <$a(k)>
set a(k) "a\n$x"
puts <$a(k)>
set a(k) Q
append a(k) "\$x"
puts <$a(k)>
lappend a(k) "\$x"
puts <$a(k)>
set a(k) "\$x"
puts <$a(k)>
set a(k) Q
append a(k) \$x
puts <$a(k)>
lappend a(k) \$x
puts <$a(k)>
set a(k) \$x
puts <$a(k)>
set a(k) Q
append a(k) \[x\]
puts <$a(k)>
lappend a(k) \[x\]
puts <$a(k)>
set a(k) \[x\]
puts <$a(k)>
set a(k) Q
append a(k) $x
puts <$a(k)>
lappend a(k) $x
puts <$a(k)>
set a(k) $x
puts <$a(k)>
set a(k) Q
append a(k) [x]
puts <$a(k)>
lappend a(k) [x]
puts <$a(k)>
set a(k) [x]
puts <$a(k)>
set a(k) Q
append a(k) a$x\n
puts <$a(k)>
lappend a(k) a$x\n
puts <$a(k)>
set a(k) a$x\n
puts <$a(k)>
set a(k) Q
append a(k) { }
puts <$a(k)>
lappend a(k) { }
puts <$a(k)>
set a(k) { }
puts <$a(k)>
set a(k) Q
append a(k) ""
puts <$a(k)>
lappend a(k) ""
puts <$a(k)>
set a(k) ""
puts <$a(k)>
set a(k) Q
append a(k) {a\
  b}
puts <$a(k)>
lappend a(k) {a\
  b}
puts <$a(k)>
set a(k) {a\
  b}
puts <$a(k)>
set a(k) Q
append a(k) "{$x}"
puts <$a(k)>
lappend a(k) "{$x}"
puts <$a(k)>
set a(k) "{$x}"
puts <$a(k)>
set a(k) Q
append a(k) \{
puts <$a(k)>
lappend a(k) \{
puts <$a(k)>
set a(k) \{
puts <$a(k)>
set a(k) Q
append a(k) {\{}
puts <$a(k)>
lappend a(k) {\{}
puts <$a(k)>
set a(k) {\{}
puts <$a(k)>
set a(k) Q
append a(k) \u0041
puts <$a(k)>
lappend a(k) \u0041
puts <$a(k)>
set a(k) \u0041
puts <$a(k)>
set a(k) Q
append a(k) {$x(1)}
puts <$a(k)>
lappend a(k) {$x(1)}
puts <$a(k)>
set a(k) {$x(1)}
puts <$a(k)>
set a(k) Q
append a(k) ${x}
puts <$a(k)>
lappend a(k) ${x}
puts <$a(k)>
set a(k) ${x}
puts <$a(k)>
set a(k) Q
append a(k) {${x}}
puts <$a(k)>
lappend a(k) {${x}}
puts <$a(k)>
set a(k) {${x}}
puts <$a(k)>
set a(k) Q
append a(k) \\
puts <$a(k)>
lappend a(k) \\
puts <$a(k)>
set a(k) \\
puts <$a(k)>
set a(k) Q
append a(k) {\\}
puts <$a(k)>
lappend a(k) {\\}
puts <$a(k)>
set a(k) {\\}
puts <$a(k)>
}
p

