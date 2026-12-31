oo::class create C {method k {} {}}
oo::define C self forward f list
[C new] f
