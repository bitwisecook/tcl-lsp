# tcl-lsp: stub db_eval {sql script:body}
proc p {} {
    db_eval {select 1} {puts row}
}
p
