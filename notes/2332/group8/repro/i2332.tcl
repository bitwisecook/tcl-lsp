set ::seen 0
proc x {} {return $::seen}
proc y {} {return [set ::seen]}
proc z {} {global seen; return $seen}
proc w {} {return $::ns::v}
