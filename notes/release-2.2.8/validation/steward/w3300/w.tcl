proc a {} { regsub b $n X n; return $n }
proc b {} { set n 1; regsub b $n X n; return $n }
proc c {l} { foreach l $l { puts $l; unset l } }
