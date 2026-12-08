package require bibtex
proc rec {args} {}
set o -recordcommand
::bibtex::parse -command handle $o rec
