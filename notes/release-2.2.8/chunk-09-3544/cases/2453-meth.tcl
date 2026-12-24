package require bibtex
oo::class create C {method f {} {set o -recordcommand
::bibtex::parse -command h $o rec}}
