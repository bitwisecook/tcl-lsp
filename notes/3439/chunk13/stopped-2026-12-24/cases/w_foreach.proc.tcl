proc x {} {return RAN}
proc p {} {
set x VAL
foreach i {$x} {puts <$i>}
puts [llength [concat {$x} {$x}]]
puts [join [split {$x} {}] ,]
foreach i {[x]} {puts <$i>}
puts [llength [concat {[x]} {[x]}]]
puts [join [split {[x]} {}] ,]
foreach i {\n} {puts <$i>}
puts [llength [concat {\n} {\n}]]
puts [join [split {\n} {}] ,]
foreach i {a$x [x]\t} {puts <$i>}
puts [llength [concat {a$x [x]\t} {a$x [x]\t}]]
puts [join [split {a$x [x]\t} {}] ,]
foreach i \n {puts <$i>}
puts [llength [concat \n \n]]
puts [join [split \n {}] ,]
foreach i a\tb {puts <$i>}
puts [llength [concat a\tb a\tb]]
puts [join [split a\tb {}] ,]
foreach i "a\n$x" {puts <$i>}
puts [llength [concat "a\n$x" "a\n$x"]]
puts [join [split "a\n$x" {}] ,]
foreach i "\$x" {puts <$i>}
puts [llength [concat "\$x" "\$x"]]
puts [join [split "\$x" {}] ,]
foreach i \$x {puts <$i>}
puts [llength [concat \$x \$x]]
puts [join [split \$x {}] ,]
foreach i \[x\] {puts <$i>}
puts [llength [concat \[x\] \[x\]]]
puts [join [split \[x\] {}] ,]
foreach i $x {puts <$i>}
puts [llength [concat $x $x]]
puts [join [split $x {}] ,]
foreach i [x] {puts <$i>}
puts [llength [concat [x] [x]]]
puts [join [split [x] {}] ,]
foreach i a$x\n {puts <$i>}
puts [llength [concat a$x\n a$x\n]]
puts [join [split a$x\n {}] ,]
foreach i { } {puts <$i>}
puts [llength [concat { } { }]]
puts [join [split { } {}] ,]
foreach i "" {puts <$i>}
puts [llength [concat "" ""]]
puts [join [split "" {}] ,]
foreach i {a\
  b} {puts <$i>}
puts [llength [concat {a\
  b} {a\
  b}]]
puts [join [split {a\
  b} {}] ,]
foreach i "{$x}" {puts <$i>}
puts [llength [concat "{$x}" "{$x}"]]
puts [join [split "{$x}" {}] ,]
foreach i \u0041 {puts <$i>}
puts [llength [concat \u0041 \u0041]]
puts [join [split \u0041 {}] ,]
foreach i {$x(1)} {puts <$i>}
puts [llength [concat {$x(1)} {$x(1)}]]
puts [join [split {$x(1)} {}] ,]
foreach i ${x} {puts <$i>}
puts [llength [concat ${x} ${x}]]
puts [join [split ${x} {}] ,]
foreach i {${x}} {puts <$i>}
puts [llength [concat {${x}} {${x}}]]
puts [join [split {${x}} {}] ,]
foreach i \\ {puts <$i>}
puts [llength [concat \\ \\]]
puts [join [split \\ {}] ,]
foreach i {\\} {puts <$i>}
puts [llength [concat {\\} {\\}]]
puts [join [split {\\} {}] ,]
}
p

