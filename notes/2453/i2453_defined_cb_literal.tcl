package require bibtex
proc handle {args} {}
proc rec {args} {}
::bibtex::parse -command handle -recordcommand rec
