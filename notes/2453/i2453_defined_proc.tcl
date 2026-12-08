package require bibtex
proc handle {args} {}
proc rec {args} {}
proc f {} {
    set o -recordcommand
    ::bibtex::parse -command handle $o rec
}
