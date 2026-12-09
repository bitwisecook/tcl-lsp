foreach {label v} [list \
  "a {b\\ } c"      [concat a {b\ } c] \
  "a {b\\   } c"    [concat a {b\   } c] \
  "a {b\\\\   } c"  [concat a {b\\   } c] \
  "a {b\\\\ } c"    [concat a {b\\ } c] \
  "a {b\\\\\\ } c"  [concat a {b\\\ } c] \
  "{b\\ }"          [concat {b\ }] \
  "a {b\\\t\t} c"   [concat a "b\\\t\t" c] \
  ] {
  puts [format "%-16s -> |%s| len=%d llength=%s" $label $v [string length $v] [catch {llength $v} n; set n]]
}
