foreach {label script} {
  "lrange {a b c} 3 end" {lrange {a b c} 3 end}
  "lrange {a b c} 5 end" {lrange {a b c} 5 end}
  "lrange {a b c} 5 1" {lrange {a b c} 5 1}
  "lrange {a b c} 2 end" {lrange {a b c} 2 end}
  "lrange {a b c} -5 -1" {lrange {a b c} -5 -1}
  "lrange {a b c} 1 0" {lrange {a b c} 1 0}
  "string range abc 3 end" {string range abc 3 end}
  "string range abc 5 end" {string range abc 5 end}
  "string range abc 2 end" {string range abc 2 end}
  "string replace abc 3 end X" {string replace abc 3 end X}
  "string replace abc 5 9 X" {string replace abc 5 9 X}
  "string replace abc 2 end X" {string replace abc 2 end X}
  "lreplace {a b c} 2 end X" {lreplace {a b c} 2 end X}
  "lreplace {a b c} 2 1 X" {lreplace {a b c} 2 1 X}
} {
  if {[catch $script r]} { puts "$label => ERROR: $r" } else { puts "$label => <$r>" }
}
