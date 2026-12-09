# tcl-lsp: stubs-begin
# tcl-lsp: stub db_eval {sql script:body}
# tcl-lsp: stubs-end
proc p {} {
    db_eval {select 1} {puts row}
}
p
