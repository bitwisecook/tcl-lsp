# tcl-lsp: stubs-begin
# tcl-lsp: stub db_query {sql} -frame none -pure
# tcl-lsp: stubs-end
set g 5
db_query {select 1}
puts five


# -------------
# optimised: 1 rewrite(s)
# O112  Eliminate constant if (condition is always true)
