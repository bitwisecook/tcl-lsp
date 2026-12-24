proc f {p} {if 0 {return $b}; set b 5; if {$p} {return $b}; return x$b}
