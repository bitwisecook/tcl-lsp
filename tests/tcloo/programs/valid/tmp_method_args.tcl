oo::class create C {method m {a args} {llength $args}; method n {{o 3} args} {return $o}; method o {args} {return $args}}
set c [C new]; $c m 1 2 3; $c n; $c o; $c o 1 2 3 4; puts ok
