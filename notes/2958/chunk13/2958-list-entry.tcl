proc replaceList {} {rename ::list ::originalList; proc ::list args {return NEW}; return X}
puts [eval {list [replaceList]}]
