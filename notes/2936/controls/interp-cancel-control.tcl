interp create child
puts [list cancel [catch {interp cancel child} result] $result]
puts [list child [catch {interp eval child {list ready}} result] $result]
