### w1
if {1} {puts a\ }
puts b
### w2
if {1} {puts [string length a\ ]}; puts b
### w3
if {1} {
  puts "x
  y" ;# hi \
  more
}
puts b
### w4
if {1} {puts a; # note \
}
puts b
### w5
if {1} {puts a; # note \\}; puts b
### w6
if {1} "puts a; # note"; puts b
### w7
if {1} "puts a
  puts {b
   c}
"; puts b
### w8
if {1} {
    while 1 {
        puts {a
        b}
        break
    }
    switch x {
        "x
        " {puts 1}
        x {puts "q
        r"}
    }
}
### w9
if {1} {
    if "1
      " {
       puts "a
         b"
    } else {
       puts {
         k}
    }
}
### w10
if {1} {
    set x [string length "a
      b"]; puts $x; puts [list [string length {
        z}]]
}
### w11
if {1} {
	puts "a
	b"
	puts c
}
### w12
if {1} {
    for {set i 0} {$i < 2} {
       incr i } {
       puts "$i
         b"
    }
    foreach q {
       a b } { puts "$q
          z" }
    catch {
       puts "1
        2"; error "a
          b"
    } m
    puts $m
}
### w13
if {1} {
    proc z {} {
       return "a
         b"
    }
    puts [z]
}
### w14
if {1} {
    puts a
    # c }; puts z
### w15
if {[string length abc] == 3} {
    puts a; puts "hi # there"
    # done
} else {puts c}; puts z
### w16
if {1} {
    try {
      puts "a
        b"
    } finally {
      puts "c
        d"
    }
    dict for {a b} {1 2} {
      puts "a
         b"
    }
}
### w17
proc p {} {if {1} {
     puts a
     # note }}
p
### w18
proc p {x} {if {$x} {if {1} {puts a ;# n }} else {puts b}}
p 1; p 0
### w19
switch a {a {puts 1 ;# n} b {puts 2}}; puts 3
### w20
switch a {a "puts 1 ;# n" b {puts 2}}; puts 3
### w21
switch a {a {puts "a
     b"}}
### w22
if {1} {puts "a\
     b"
     puts {a\
     b}
     puts {a\\
     b}
   puts z
  }
### w23
for {set i 3 ;# n} {0} {} {puts u}; puts $i
### w24
for {set i "a
     b"} {0} {} {puts u}; puts $i
### w25
if {1} {puts a;}; puts b
### w26
if {1} {puts a} {puts b}; puts c
### w27
if {1} {puts a\}}; puts c
### w28
if {1} {puts \{}; puts c
### w29
if {1} {puts "\}"}; puts c
### w30
if {1} puts\ a
puts c
### w31
if {1} {puts a\\}; puts c
### w32
if {1} "puts a\\t"; puts c
### w33
if {1} {
    puts a
    ;# x
   }
puts c
### w34
if {1} {

    # lead
    puts "
    x"
   }
puts c
### w35
if {1} {
    set y {
    # not comment
    }
    # comment
   } ; puts <$y>
### w36
set l {a b}
if {1} {foreach {x
    y} $l {puts "$x
       $y"}}
### w37
if {1} {
    if {[string equal "a
       b" "a
       b"]} {
         puts yes
    } elseif {"
      " eq "
      "} {puts no}
}
### w38
if {1} {
    while {[string length "a
      b"] < 3} {puts z}
    puts [expr {[string length "a
      b"]
      + 1}]
}
