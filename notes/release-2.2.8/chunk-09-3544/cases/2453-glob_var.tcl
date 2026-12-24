package require bibtex
proc f {} {global o; set o -recordcommand
::bibtex::parse -command h $o rec}
