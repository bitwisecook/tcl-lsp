CASES = [
 ('expr-badfunc','','puts [expr {nosuch([string le| abc])}]\n',0),
 ('expr-in-op','','puts [expr {"a" in [string le| abc]}]\n',0),
 ('expr-irule-op','','puts [expr {"a" starts_with [string le| abc]}]\n',0),
 ('expr-minmax','','puts [expr {max([string le| abc],1)}]\n',0),
 ('expr-pow','','puts [expr {2**[string le| abc]}]\n',0),
]
