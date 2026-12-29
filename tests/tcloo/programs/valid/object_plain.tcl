oo::object create p
oo::objdefine p {method hi {} {return hi}}
puts [p hi]; p destroy
