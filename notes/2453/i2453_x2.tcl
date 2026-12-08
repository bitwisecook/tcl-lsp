package require bibtex
set o -recordcommand
puts $o
::bibtex::parse -command handle $o rec
