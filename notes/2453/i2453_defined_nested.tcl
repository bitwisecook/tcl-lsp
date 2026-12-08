package require bibtex
proc handle {args} {}
proc rec {args} {}
set o -recordcommand
set r [::bibtex::parse -command handle $o rec]
puts $r
