package require bibtex
proc handle {args} {}
proc rec {args} {}
set o -recordcommand
::bibtex::parse -command handle $o rec
