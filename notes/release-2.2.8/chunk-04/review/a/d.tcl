### cr1
proc p {} {
    set l "a\rb"
    puts [string map {\n N \r R} $l]
    foreach x [list 1] {puts "x[string map {\n N \r R} $l]"}
}
p
### cr2
proc e {s} {puts [string map {\n N \r R} $s]}
proc p {} {
    set l "a\rb"
    e "x$l"
}
p
### cr3
proc e {s} {puts [string map {\n N \r R} $s]}
proc p {} {
    set l "a\rb"
    e $l
}
p
### cr4
proc p {a} {
    set l "a\rb"
    if {$a eq $l} {puts same}
}
p "a\rb"
### cr5
proc p {} {
    set l "a\rb"
    foreach x $l {puts $x}
}
p
### cr6
proc e {s} {puts [string map {\n N \r R} $s]}
e [expr {"a\rb"}]
### cz2
proc p {} {
    set l "a\x1ab"
    puts "x$l"
}
p
### cz3
proc p {a} {
    set l "a\x1ab"
    if {$a eq $l} {puts same}
}
p "a\x1ab"
### cz6
puts [string length [expr {"a\x1ab"}]]
### uni2
proc p {} {
    set l "\u00e9"
    puts [string length "x$l"]
    puts "x$l"
}
fconfigure stdout -encoding utf-8
p
### uni4
proc p {a} {
    set l "\u4e2d"
    if {$a eq $l} {puts same}
}
p "\u4e2d"
### uni5
fconfigure stdout -encoding utf-8
proc p {} {
    set l "\u4e2d \u00e9"
    foreach x $l {puts $x}
}
p
### uni6
puts [string length [expr {"\u4e2d"}]]
### nul2
proc p {} {
    set l "a\0b"
    puts "x$l"
}
p
### nul4
proc p {a} {
    set l "a\0b"
    if {$a eq $l} {puts same}
}
p "a\0b"
### nl2
proc p {} {
    set l "a\n#\}b"
    puts "x$l"
}
p
### bs2
proc p {} {
    set l "a\\\nb"
    puts "x$l"
}
p
### bs3
proc p {} {
    set l "a\\\n   b"
    puts "x${l}n"
}
p
### bs4
proc p {} {
    set l "a\\"
    puts "x${l}n"
}
p
### bs5
proc p {} {
    set l "a\\"
    puts "x${l}
b"
}
p
### bs6
proc p {a} {
    set l "a\\\n   b"
    if {$a eq $l} {puts same}
}
p "a\\\n   b"
### bs7
proc p {} {
    set l "a \\\n   b"
    foreach x $l {puts <$x>}
}
p
### bs8
puts [expr {"a\\\n   b"}]
### fe_q
proc p {} {
    set l "a \"b c\" \{d e\} \$x \[y\] \} z"
    foreach x [list $l 1] {puts <$x>}
}
p
### dol1
proc p {} {
    set l {$}
    puts "x${l}abc"
}
p
### dol2
proc p {} {
    set l a
    puts "$::$l"
}
puts [catch p m]:$m
### dol3
proc p {} {
    set l a
    puts "$:$l"
}
puts [catch p m]:$m
### dol4
proc p {} {
    set l a
    puts "\$$l \\$l \\\\$l"
}
p
### dol5
proc p {} {
    set l :a
    puts "$::x$l"
}
set x 4
p
### dol6
proc p {q} {
    set l b
    puts "$q$l"
}
p 1
### dol7
proc p {q} {
    set l (b)
    puts "$q$l"
}
p 1
### dol8
proc p {q} {
    set l b
    puts $q$l
}
p 1
### dol9
proc p {q} {
    set l ::b
    puts "$q$l"
}
p 1
### arr1
proc p {} {
    set k "a b"
    set arr($k) 4
    puts "$arr($k)"
}
p
### arr2
proc p {} {
    set k "x\}y"
    set arr($k) 4
    puts "z$arr($k)"
}
p
### arr3
proc p {q} {
    set k {)}
    puts "z$q($k)"
}
puts [catch {p 1} m]:$m
### bare1
proc p {} {
    set l "a b"
    puts x\ y$l
}
p
### bare2
proc p {} {
    set l "a;b"
    puts x{$l
}
p
### bare3
proc p {} {
    set l "a b"
    puts x{$l}
}
p
### bare4
proc p {} {
    set l "a b"
    puts [list x]$l]
}
p
### bare5
proc p {} {
    set l "a b"
    puts \{$l
}
p
### bare6
proc p {} {
    set l "a b"
    puts "a"$l
}
puts [catch p m]:$m
### bare7
proc p {} {
    set l "b"
    puts x\
$l
}
puts [catch p m]:$m
### head
proc p {} {
    set l "uts"
    p$l hi
}
puts [catch p m]:$m
### head2
proc p {} {
    set l "x y"
    a$l hi
}
puts [catch p m]:$m
