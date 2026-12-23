proc x {} {return RAN}
proc p {} {
set x VAL
set s Q
puts [string length {$x}]; puts [string equal {$x} {$x}]; puts [string index {$x} 0]; puts [string range {$x} 0 1]; puts [string match {$x} {$x}]; puts [string compare {$x} a]; puts [string map {a b} {$x}]
puts <$s>
set s Q
puts [string length {[x]}]; puts [string equal {[x]} {[x]}]; puts [string index {[x]} 0]; puts [string range {[x]} 0 1]; puts [string match {[x]} {[x]}]; puts [string compare {[x]} a]; puts [string map {a b} {[x]}]
puts <$s>
set s Q
puts [string length {\n}]; puts [string equal {\n} {\n}]; puts [string index {\n} 0]; puts [string range {\n} 0 1]; puts [string match {\n} {\n}]; puts [string compare {\n} a]; puts [string map {a b} {\n}]
puts <$s>
set s Q
puts [string length {a$x [x]\t}]; puts [string equal {a$x [x]\t} {a$x [x]\t}]; puts [string index {a$x [x]\t} 0]; puts [string range {a$x [x]\t} 0 1]; puts [string match {a$x [x]\t} {a$x [x]\t}]; puts [string compare {a$x [x]\t} a]; puts [string map {a b} {a$x [x]\t}]
puts <$s>
set s Q
puts [string length \n]; puts [string equal \n \n]; puts [string index \n 0]; puts [string range \n 0 1]; puts [string match \n \n]; puts [string compare \n a]; puts [string map {a b} \n]
puts <$s>
set s Q
puts [string length a\tb]; puts [string equal a\tb a\tb]; puts [string index a\tb 0]; puts [string range a\tb 0 1]; puts [string match a\tb a\tb]; puts [string compare a\tb a]; puts [string map {a b} a\tb]
puts <$s>
set s Q
puts [string length "a\n$x"]; puts [string equal "a\n$x" "a\n$x"]; puts [string index "a\n$x" 0]; puts [string range "a\n$x" 0 1]; puts [string match "a\n$x" "a\n$x"]; puts [string compare "a\n$x" a]; puts [string map {a b} "a\n$x"]
puts <$s>
set s Q
puts [string length "\$x"]; puts [string equal "\$x" "\$x"]; puts [string index "\$x" 0]; puts [string range "\$x" 0 1]; puts [string match "\$x" "\$x"]; puts [string compare "\$x" a]; puts [string map {a b} "\$x"]
puts <$s>
set s Q
puts [string length \$x]; puts [string equal \$x \$x]; puts [string index \$x 0]; puts [string range \$x 0 1]; puts [string match \$x \$x]; puts [string compare \$x a]; puts [string map {a b} \$x]
puts <$s>
set s Q
puts [string length \[x\]]; puts [string equal \[x\] \[x\]]; puts [string index \[x\] 0]; puts [string range \[x\] 0 1]; puts [string match \[x\] \[x\]]; puts [string compare \[x\] a]; puts [string map {a b} \[x\]]
puts <$s>
set s Q
puts [string length $x]; puts [string equal $x $x]; puts [string index $x 0]; puts [string range $x 0 1]; puts [string match $x $x]; puts [string compare $x a]; puts [string map {a b} $x]
puts <$s>
set s Q
puts [string length [x]]; puts [string equal [x] [x]]; puts [string index [x] 0]; puts [string range [x] 0 1]; puts [string match [x] [x]]; puts [string compare [x] a]; puts [string map {a b} [x]]
puts <$s>
set s Q
puts [string length a$x\n]; puts [string equal a$x\n a$x\n]; puts [string index a$x\n 0]; puts [string range a$x\n 0 1]; puts [string match a$x\n a$x\n]; puts [string compare a$x\n a]; puts [string map {a b} a$x\n]
puts <$s>
set s Q
puts [string length { }]; puts [string equal { } { }]; puts [string index { } 0]; puts [string range { } 0 1]; puts [string match { } { }]; puts [string compare { } a]; puts [string map {a b} { }]
puts <$s>
set s Q
puts [string length ""]; puts [string equal "" ""]; puts [string index "" 0]; puts [string range "" 0 1]; puts [string match "" ""]; puts [string compare "" a]; puts [string map {a b} ""]
puts <$s>
set s Q
puts [string length {a\
  b}]; puts [string equal {a\
  b} {a\
  b}]; puts [string index {a\
  b} 0]; puts [string range {a\
  b} 0 1]; puts [string match {a\
  b} {a\
  b}]; puts [string compare {a\
  b} a]; puts [string map {a b} {a\
  b}]
puts <$s>
set s Q
puts [string length "{$x}"]; puts [string equal "{$x}" "{$x}"]; puts [string index "{$x}" 0]; puts [string range "{$x}" 0 1]; puts [string match "{$x}" "{$x}"]; puts [string compare "{$x}" a]; puts [string map {a b} "{$x}"]
puts <$s>
set s Q
puts [string length \{]; puts [string equal \{ \{]; puts [string index \{ 0]; puts [string range \{ 0 1]; puts [string match \{ \{]; puts [string compare \{ a]; puts [string map {a b} \{]
puts <$s>
set s Q
puts [string length {\{}]; puts [string equal {\{} {\{}]; puts [string index {\{} 0]; puts [string range {\{} 0 1]; puts [string match {\{} {\{}]; puts [string compare {\{} a]; puts [string map {a b} {\{}]
puts <$s>
set s Q
puts [string length \u0041]; puts [string equal \u0041 \u0041]; puts [string index \u0041 0]; puts [string range \u0041 0 1]; puts [string match \u0041 \u0041]; puts [string compare \u0041 a]; puts [string map {a b} \u0041]
puts <$s>
set s Q
puts [string length {$x(1)}]; puts [string equal {$x(1)} {$x(1)}]; puts [string index {$x(1)} 0]; puts [string range {$x(1)} 0 1]; puts [string match {$x(1)} {$x(1)}]; puts [string compare {$x(1)} a]; puts [string map {a b} {$x(1)}]
puts <$s>
set s Q
puts [string length ${x}]; puts [string equal ${x} ${x}]; puts [string index ${x} 0]; puts [string range ${x} 0 1]; puts [string match ${x} ${x}]; puts [string compare ${x} a]; puts [string map {a b} ${x}]
puts <$s>
set s Q
puts [string length {${x}}]; puts [string equal {${x}} {${x}}]; puts [string index {${x}} 0]; puts [string range {${x}} 0 1]; puts [string match {${x}} {${x}}]; puts [string compare {${x}} a]; puts [string map {a b} {${x}}]
puts <$s>
set s Q
puts [string length \\]; puts [string equal \\ \\]; puts [string index \\ 0]; puts [string range \\ 0 1]; puts [string match \\ \\]; puts [string compare \\ a]; puts [string map {a b} \\]
puts <$s>
set s Q
puts [string length {\\}]; puts [string equal {\\} {\\}]; puts [string index {\\} 0]; puts [string range {\\} 0 1]; puts [string match {\\} {\\}]; puts [string compare {\\} a]; puts [string map {a b} {\\}]
puts <$s>
}
p

