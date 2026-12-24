### u1
proc p {} {set k "日本"; puts "é$k\}"; puts z}
p
### u2
proc p {} {set k "ab"; puts "e$k\}"; puts z}
p
### u3
proc p {k} {puts "é$k\}"; puts z}
p a
### u4
proc p {} {set k "日本"; puts "$k\}"; puts z}
p
### u5
proc p {} {set k "日本"; puts "é$k"; puts z}
p
### u6
proc p {} {set k "日本"; puts "$k\{ a"; puts "b c"}
p
### u7
proc p {} {set k "é b"; puts "x$k\}"; puts "a b"}
p
### h1
proc p {l} {puts "\x4$l"}
p 1
### h2
proc p {l} {puts "a\x41$l"}
p 1
### h3
proc p {l} {puts "\t$l"; puts "\6$l"; puts "\u4$l"}
p 1
### h4
puts "\x4"
### h5
set l 1; puts "\x4$l"
### h6
proc p {l} {puts "\x4[string trim $l]"}
p 1
### h7
proc p {} {set l 1; puts "\x4$l"}
p
### e1
proc hid {} {return 1}
puts [hi\x64]
### n1
proc f {} {set "a{b" 1; puts [set "a{b"]}
f
### n2
proc f {} {set {a{b} 1; puts [set {a{b}]; puts "}"}
f
### n3
proc f {} {set "a b" 1; puts [set "a b"]}
f
### n4
proc f {} {set {a\
b} 1; puts [set {a b}]}
f
### n5
proc f {} {set "a;b" 1; puts [set "a;b"]; set {c$d} 2; puts [set {c$d}]}
f
### n6
proc f {} {set "a{b" 1; puts ${a{b}; puts "}"}
f
### n7
proc f {} {set "abc{d" 1; set abc 5; puts [set "abc{d"]$abc; puts "}"}
f
### b1
puts a\
### b2
puts "a b"; puts a\