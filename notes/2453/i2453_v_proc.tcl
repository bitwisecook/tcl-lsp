package require bibtex
proc f {} {
    set o -recordcommand
    ::bibtex::parse -command handle $o rec
}
