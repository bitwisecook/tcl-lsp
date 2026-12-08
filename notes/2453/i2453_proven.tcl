package require bibtex
set o [string range -recordcommandxx 0 13]
::bibtex::parse -command handle $o rec
