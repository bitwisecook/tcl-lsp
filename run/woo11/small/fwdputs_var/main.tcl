oo::class create C {forward m puts -nonewline stderr}
set o [C new]
$o m hello
