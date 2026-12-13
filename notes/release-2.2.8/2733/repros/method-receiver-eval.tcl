oo::class create C {method f {} {return [string le abc]}}
set obj [C new]
oo::objdefine $obj export eval
$obj eval {proc string args {return receiver-local}}
puts [$obj f]
