package require bibtex
set o -recordcommand
set r [::bibtex::parse -command handle $o rec]
