proc p {} { puts [interp eval vectorCoreChild {set x 1}] }; p
