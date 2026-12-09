proc p {v} { namespace upvar ::mypkg $v local; return $local }
