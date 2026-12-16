proc g {items} {set acc {}; foreach x $items {lappend acc $x; set acc "$acc,"}; return $acc}
puts [g {1 2 3}]
