# tcl-lsp: stubs-begin
# tcl-lsp: stub db_query {sql} -frame own -pure
# tcl-lsp: stubs-end
proc p {} {
    set g 5
    db_query {select 1}
    puts five
}
p


# -------------
# optimised: 1 rewrite(s)
# O112  Eliminate constant if (condition is always true)
