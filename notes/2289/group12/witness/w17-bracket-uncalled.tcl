proc New {} { interp create vectorCoreChild }
puts [interp eval vectorCoreChild {set x VALUE}]
