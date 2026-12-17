namespace eval lib {proc format args {return U}; namespace export format}
catch {namespace import ::lib::format}
puts [format %b 5]
