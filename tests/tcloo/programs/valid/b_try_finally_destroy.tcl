oo::class create C {method m {} {return 1}}
proc p {} {set o [C new]; try {return [$o m]} finally {$o destroy}}
puts [p]
