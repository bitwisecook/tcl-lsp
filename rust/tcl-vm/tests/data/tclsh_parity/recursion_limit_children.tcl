# The recursion limit a child interpreter starts with.
interp recursionlimit {} 321; interp create c; puts [interp recursionlimit c]
interp create {c d}; puts [interp recursionlimit {c d}]; interp create -safe s; puts [interp recursionlimit s]
