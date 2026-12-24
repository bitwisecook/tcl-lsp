# regexps: repeated, cached, re-flagged, line anchors, captures, variables, errors
proc t {args} { puts "$args => [catch {uplevel 1 $args} r] $r" }
foreach pass {1 2 3} {
  foreach s [list "ab1 ab22\nab333 x" "" "\u00e9b1 \u00e9b22 z" aaaaab "foo.bar-9.8"] {
    foreach re {{[0-9]+} {^ab} {(a|b)+([0-9]*)} {x*} {\m.} {(a+)+b} {(.)\1} {a(?=b)} {[[:alpha:]]{2,3}} {b$} {} {.} {[^a-z ]} {a{0,3}b}} {
      t regexp -all -inline $re $s
      t regexp -all -inline -indices $re $s
      t regexp -line -all -inline $re $s
      t regexp -nocase $re [string toupper $s]
      t regsub -all $re $s {<\0>}
      t regsub -all -nocase $re $s {[\1&]}
      t regsub -start 2 $re $s Z
      set v none; t regexp $re $s v; puts $v
    }
  }
  foreach bad {( {a**} {[a} {a{2,1}} {\\} {*a}} { t regexp $bad abc; t regsub $bad abc x }
  t regexp -about {(a)(b)}
  t switch -regexp -- ab12 {{^[0-9]} {list no} {[0-9]+$} {list yes}}
  t lsearch -regexp {alpha beta gamma} {^g}
}
for {set i 0} {$i < 300} {incr i} { if {![regexp "^x${i}(y)?\$" x$i]} { puts "miss $i" } }
puts done
