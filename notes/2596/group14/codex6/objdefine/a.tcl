oo::class create Actual { method greet {} { return a } }
oo::class create Kid { method greet {} { return k } }
oo::objdefine Kid method new {} { return [Actual new] }
