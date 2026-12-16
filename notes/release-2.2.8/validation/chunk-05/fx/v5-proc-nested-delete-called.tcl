interp create kid
proc rm {} { catch {list [interp delete kid]} }
rm
puts [interp eval kid {set x 1}]
