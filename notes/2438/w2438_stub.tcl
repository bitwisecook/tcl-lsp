# tcl-lsp: stubs-begin
# tcl-lsp: stub split {args}
# tcl-lsp: stubs-end
lindex [split a,b,c ,] 9
string index [format %s [split abc ,]] 9
set l [split a,b,c ,]
lindex $l 9
