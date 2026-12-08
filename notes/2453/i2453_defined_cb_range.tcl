package require bibtex
proc handle {args} {}
proc rec {args} {}
set o [string range -recordcommandxx 0 13]
::bibtex::parse -command handle $o rec
