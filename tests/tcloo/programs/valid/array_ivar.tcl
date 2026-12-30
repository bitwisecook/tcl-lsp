oo::class create C {variable opt; constructor {args} {array set opt {-a 1 -b 2}; array set opt $args}; method cget {k} {return $opt($k)}; method configure {args} {foreach {k v} $args {set opt($k) $v}}}
set o [C new -a 5]; $o configure -b 3; puts [$o cget -a][$o cget -b]
