proc x {} {return RAN}
proc p {} {
set x VAL
set s {}
dict append s k {$x}
puts <$s>
puts [dict lappend s k2 {$x}]
puts [dict get [dict create {$x} v] {$x}]
dict unset s {$x}
puts $s
set s {}
dict append s k {[x]}
puts <$s>
puts [dict lappend s k2 {[x]}]
puts [dict get [dict create {[x]} v] {[x]}]
dict unset s {[x]}
puts $s
set s {}
dict append s k {\n}
puts <$s>
puts [dict lappend s k2 {\n}]
puts [dict get [dict create {\n} v] {\n}]
dict unset s {\n}
puts $s
set s {}
dict append s k {a$x [x]\t}
puts <$s>
puts [dict lappend s k2 {a$x [x]\t}]
puts [dict get [dict create {a$x [x]\t} v] {a$x [x]\t}]
dict unset s {a$x [x]\t}
puts $s
set s {}
dict append s k \n
puts <$s>
puts [dict lappend s k2 \n]
puts [dict get [dict create \n v] \n]
dict unset s \n
puts $s
set s {}
dict append s k a\tb
puts <$s>
puts [dict lappend s k2 a\tb]
puts [dict get [dict create a\tb v] a\tb]
dict unset s a\tb
puts $s
set s {}
dict append s k "a\n$x"
puts <$s>
puts [dict lappend s k2 "a\n$x"]
puts [dict get [dict create "a\n$x" v] "a\n$x"]
dict unset s "a\n$x"
puts $s
set s {}
dict append s k "\$x"
puts <$s>
puts [dict lappend s k2 "\$x"]
puts [dict get [dict create "\$x" v] "\$x"]
dict unset s "\$x"
puts $s
set s {}
dict append s k \$x
puts <$s>
puts [dict lappend s k2 \$x]
puts [dict get [dict create \$x v] \$x]
dict unset s \$x
puts $s
set s {}
dict append s k \[x\]
puts <$s>
puts [dict lappend s k2 \[x\]]
puts [dict get [dict create \[x\] v] \[x\]]
dict unset s \[x\]
puts $s
set s {}
dict append s k $x
puts <$s>
puts [dict lappend s k2 $x]
puts [dict get [dict create $x v] $x]
dict unset s $x
puts $s
set s {}
dict append s k [x]
puts <$s>
puts [dict lappend s k2 [x]]
puts [dict get [dict create [x] v] [x]]
dict unset s [x]
puts $s
set s {}
dict append s k a$x\n
puts <$s>
puts [dict lappend s k2 a$x\n]
puts [dict get [dict create a$x\n v] a$x\n]
dict unset s a$x\n
puts $s
set s {}
dict append s k { }
puts <$s>
puts [dict lappend s k2 { }]
puts [dict get [dict create { } v] { }]
dict unset s { }
puts $s
set s {}
dict append s k ""
puts <$s>
puts [dict lappend s k2 ""]
puts [dict get [dict create "" v] ""]
dict unset s ""
puts $s
set s {}
dict append s k {a\
  b}
puts <$s>
puts [dict lappend s k2 {a\
  b}]
puts [dict get [dict create {a\
  b} v] {a\
  b}]
dict unset s {a\
  b}
puts $s
set s {}
dict append s k "{$x}"
puts <$s>
puts [dict lappend s k2 "{$x}"]
puts [dict get [dict create "{$x}" v] "{$x}"]
dict unset s "{$x}"
puts $s
set s {}
dict append s k \{
puts <$s>
puts [dict lappend s k2 \{]
puts [dict get [dict create \{ v] \{]
dict unset s \{
puts $s
set s {}
dict append s k {\{}
puts <$s>
puts [dict lappend s k2 {\{}]
puts [dict get [dict create {\{} v] {\{}]
dict unset s {\{}
puts $s
set s {}
dict append s k \u0041
puts <$s>
puts [dict lappend s k2 \u0041]
puts [dict get [dict create \u0041 v] \u0041]
dict unset s \u0041
puts $s
set s {}
dict append s k {$x(1)}
puts <$s>
puts [dict lappend s k2 {$x(1)}]
puts [dict get [dict create {$x(1)} v] {$x(1)}]
dict unset s {$x(1)}
puts $s
set s {}
dict append s k ${x}
puts <$s>
puts [dict lappend s k2 ${x}]
puts [dict get [dict create ${x} v] ${x}]
dict unset s ${x}
puts $s
set s {}
dict append s k {${x}}
puts <$s>
puts [dict lappend s k2 {${x}}]
puts [dict get [dict create {${x}} v] {${x}}]
dict unset s {${x}}
puts $s
set s {}
dict append s k \\
puts <$s>
puts [dict lappend s k2 \\]
puts [dict get [dict create \\ v] \\]
dict unset s \\
puts $s
set s {}
dict append s k {\\}
puts <$s>
puts [dict lappend s k2 {\\}]
puts [dict get [dict create {\\} v] {\\}]
dict unset s {\\}
puts $s
}
p

