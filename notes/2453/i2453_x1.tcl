package require bibtex
set o -recordcommand
::bibtex::parse -command handle -recordcommand rec
puts $o
