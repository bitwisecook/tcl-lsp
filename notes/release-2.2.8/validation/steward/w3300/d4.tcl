proc a {} { foreach {a b} [list $b $a] break; return $a }
