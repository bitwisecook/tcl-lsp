proc outer {} {proc inner {} {return [string le abc]}; return [inner]}
puts [outer]
