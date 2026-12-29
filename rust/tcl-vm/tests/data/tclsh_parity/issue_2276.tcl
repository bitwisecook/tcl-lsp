# #2276: tclvm: interp create treats a multi-component interpreter path as a literal child name
interp create a
puts [interp create {a x2}]
puts [list [interp children a]]
puts [interp exists {a x2}]
