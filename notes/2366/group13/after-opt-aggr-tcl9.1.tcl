# tcl-lsp: stubs-begin
# tcl-lsp: stub db_query {sql} -frame own
# tcl-lsp: stubs-end
proc p {} {
    
    db_query {select 1}
    puts five
}
p


# -------------
# optimised: 2 rewrite(s)
# O112  Eliminate constant if (condition is always true)
# O126  Remove unused variable assignment
