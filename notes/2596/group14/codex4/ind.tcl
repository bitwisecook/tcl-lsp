oo::class create Actual { method greet {} { return a } }
oo::class create Kid { method greet {} { return k } }
puts [[Kid new] greet]
rename Kid Saved
interp alias {} Kid {} Actual
puts [[Kid new] greet]
puts [[Saved new] greet]
