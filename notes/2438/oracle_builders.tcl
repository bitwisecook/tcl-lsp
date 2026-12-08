foreach {label script} {
  "lrepeat 0 a" {lrepeat 0 a}
  "lrepeat 3" {lrepeat 3}
  "lrepeat 010 a (len)" {llength [lrepeat 010 a]}
  "lrepeat -1 a" {lrepeat -1 a}
  "lreverse {}" {lreverse {}}
  "lreverse {c b a}" {lreverse {c b a}}
  "concat a {b c}" {concat a {b c}}
  "concat { a } {b }" {concat { a } {b }}
  "join {{a b} c}" {join {{a b} c}}
  "join {a b c} {}" {join {a b c} {}}
  "lrange {a b c d e f g h i j k l} 010 end" {lrange {a b c d e f g h i j k l} 010 end}
  "lsort {c b a}" {lsort {c b a}}
  "string repeat a 3" {string repeat a 3}
  "string repeat a 010 (len)" {string length [string repeat a 010]}
} {
  if {[catch $script r]} { puts "$label => ERROR: $r" } else { puts "$label => <$r>" }
}
