if {[info tclversion] < 8.6} {puts skipped; return}
proc rep x {regsub {,.*| with a ref.*} [string range [::tcl::unsupported::representation $x] 11 end] {}}
proc p {n body} {proc t {{v a}} $body; puts "$n: [t]"}
p range {set h [binary format a* hello]; rep [string range $h 1 3]}
p index {set h [binary format a* hello]; rep [string index $h 1]}
p head {set h [binary format a* hello]; set r [string replace $h 0 1]; list [rep $h] [rep $r]}
p middle {set h [binary format a* hello]; set r [string replace $h 1 2]; list [rep $h] [rep $r]}
p tail {set h [binary format a* hello]; set r [string replace $h 3 end]; list [rep $h] [rep $r] $r}
p none {set h [binary format a* hello]; set r [string replace $h 7 9]; list [rep $h] [rep $r] $r}
p reverse {set h [binary format a* hello]; set r [string reverse $h]; list [rep $h] [rep $r]}
p repeat {set h [binary format a* hello]; set r [string repeat $h 2]; list [rep $h] [rep $r]}
p map {set h [binary format a* hello]; set r [string map {l m} $h]; list [rep $h] [rep $r]}
p cat {rep [string cat [binary format a* h] [binary format a* i]]}
