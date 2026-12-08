package require bibtex
proc handle {args} {}
set o -recordcommand
::bibtex::parse -command handle $o rec
