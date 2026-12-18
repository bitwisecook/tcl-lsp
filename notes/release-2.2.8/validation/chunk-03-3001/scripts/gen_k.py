#!/usr/bin/env python3
"""Second wave: the caller's link to `n` is made by a command the optimiser cannot resolve statically (follow-up to h_caller_callee_link_oo)."""
from pathlib import Path
root = Path(__file__).resolve().parent.parent
fx = root / 'fx'
HEAD = 'set ::n 0\nnamespace eval ns {variable n 0}\n'
DRV = open(fx/'h_ns_caller_var_link.tcl').read().split('\n\n',1)[1].replace('ns::q','q')
G = 'proc ginc {} {global n; incr n}\n'
K = {
 'oo_method':      'oo::class create C {method l {} {uplevel 1 {global n}}}\nC create o\n' + G + 'proc q {f} {o l; set n 1; ginc; return $n}',
 'oo_method_late': 'proc q {f} {o l; set n 1; ginc; return $n}\n' + G + 'oo::class create C {method l {} {uplevel 1 {global n}}}\nC create o',
 'oo_method_after':'oo::class create C {method l {} {uplevel 1 {global n}}}\nC create o\n' + G + 'proc q {f} {set n 1; o l; ginc; return $n}',
 'oo_my_chain':    'oo::class create C {method l {} {uplevel 1 {global n}}; method m {} {my l}}\nC create o\n' + G + 'proc q {f} {o m; set n 1; ginc; return $n}',
 'oo_upvar_name':  'oo::class create C {method l {nm} {uplevel 1 [list global $nm]}}\nC create o\n' + G + 'proc q {f} {o l n; set n 1; ginc; return $n}',
 'oo_nsvar':       'oo::class create C {method l {} {uplevel 1 {upvar #0 ns::n n}}}\nC create o\nnamespace eval ns {proc inc {} {variable n; incr n}}\nproc q {f} {o l; set n 1; ns::inc; return $n}',
 'oo_nsupvar':     'oo::class create C {method l {} {uplevel 1 {namespace upvar ns n n}}}\nC create o\nnamespace eval ns {proc inc {} {variable n; incr n}}\nproc q {f} {o l; set n 1; ns::inc; return $n}',
 'oo_class_method':'oo::class create C {self method l {} {uplevel 1 {global n}}}\n' + G + 'proc q {f} {C l; set n 1; ginc; return $n}',
 'oo_new':         'oo::class create C {method l {} {uplevel 1 {global n}}}\n' + G + 'proc q {f} {set o [C new]; $o l; set n 1; ginc; return $n}',
 'oo_new2':        'oo::class create C {method l {} {uplevel 1 {global n}}}\n' + G + 'proc q {f} {[C new] l; set n 1; ginc; return $n}',
 'ens':            'namespace eval ens {proc l {} {uplevel 1 {global n}}; namespace export l; namespace ensemble create}\n' + G + 'proc q {f} {ens l; set n 1; ginc; return $n}',
 'ens_map':        'namespace eval ens {proc _l {} {uplevel 1 {global n}}; namespace ensemble create -map {l _l}}\n' + G + 'proc q {f} {ens l; set n 1; ginc; return $n}',
 'dyn_cmd':        'proc linkg {} {uplevel 1 {global n}}\n' + G + 'proc q {f} {set c linkg; $c; set n 1; ginc; return $n}',
 'dyn_cmd_prefix': 'proc linkg {} {uplevel 1 {global n}}\n' + G + 'proc q {f} {set c {linkg}; {*}$c; set n 1; ginc; return $n}',
 'eval_cmd':       'proc linkg {} {uplevel 1 {global n}}\n' + G + 'proc q {f} {eval linkg; set n 1; ginc; return $n}',
 'eval_var':       'proc linkg {} {uplevel 1 {global n}}\n' + G + 'proc q {f} {set c linkg; eval $c; set n 1; ginc; return $n}',
 'uplevel_cmd':    'proc linkg {} {uplevel 1 {global n}}\n' + G + 'proc q {f} {uplevel 0 linkg; set n 1; ginc; return $n}',
 'alias_late':     G + 'proc q {f} {la; set n 1; ginc; return $n}\nproc linkg {} {uplevel 1 {global n}}\ninterp alias {} la {} linkg',
 'alias_chain':    'proc linkg {} {uplevel 1 {global n}}\ninterp alias {} la {} linkg\ninterp alias {} lb {} la\n' + G + 'proc q {f} {lb; set n 1; ginc; return $n}',
 'rename_into':    'proc zz {} {uplevel 1 {global n}}\n' + G + 'proc q {f} {linkg; set n 1; ginc; return $n}\nrename zz linkg',
 'unknown_ns':     'namespace eval ns {proc unknown {args} {uplevel 1 {global n}}}\nnamespace path ns\n' + G + 'proc q {f} {nosuch; set n 1; ginc; return $n}',
 'apply_arg':      'set ::lam {{} {uplevel 1 {global n}}}\n' + G + 'proc q {f} {apply $::lam; set n 1; ginc; return $n}',
 'apply_lit':      G + 'proc q {f} {apply {{} {uplevel 1 {global n}}}; set n 1; ginc; return $n}',
 'trace_exec':     G + 'trace add execution ginc enter {apply {args {uplevel #1 {global n}}}}\nproc q {f} {set n 1; ginc; return $n}',
 'interp_alias_oo':'oo::class create C {method l {} {uplevel 1 {global n}}}\nC create o\ninterp alias {} la {} o l\n' + G + 'proc q {f} {la; set n 1; ginc; return $n}',
 'forward':        'oo::class create C {method l {} {uplevel 1 {global n}}; forward l2 my l}\nC create o\n' + G + 'proc q {f} {o l2; set n 1; ginc; return $n}',
 'ns_proc_ok':     'proc linkg {} {uplevel 1 {global n}}\n' + G + 'proc q {f} {linkg; set n 1; ginc; return $n}',
 'ns_proc_nsvar':  'proc linkg {} {uplevel 1 {namespace upvar ns n n}}\nnamespace eval ns {proc inc {} {variable n; incr n}}\nproc q {f} {linkg; set n 1; ns::inc; return $n}',
}
for k, b in K.items():
    (fx / f'k_{k}.tcl').write_text(f'puts "FXMARK k_{k}"\n{HEAD}{b}\n\n{DRV}')
print(len(K))
