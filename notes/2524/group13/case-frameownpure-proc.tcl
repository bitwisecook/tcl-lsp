# tcl-lsp: stubs-begin
# tcl-lsp: stub db_query {sql} -frame own -pure
# tcl-lsp: stubs-end
proc p {} {
    set g 5
    db_query {select 1}
    if {$g == 5} {puts five} else {puts other}
}
p
