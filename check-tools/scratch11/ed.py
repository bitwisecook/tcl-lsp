s=open('gen.py').read()
s=s.replace("ind=lambda s:'","""EV=os.environ.get('EV')
def early(e):
    \"\"\"EV=1: a command that runs a script before the way out; half of the scripts can't leave the body\"\"\"
    s=obj(*e);c=cond()
    if R.random()<.5:return R.choice(['eval $::cfg\\n','eval {set z 3}\\n','time {set z 3}\\n','time $::cfg\\n','apply {{} {set z 3}}\\n','apply {{} {return 3}}\\n','namespace eval :: {set zz 3}\\n','namespace eval :: $::cfg\\n','uplevel 1 {set zz 3}\\n','uplevel #0 {set zz 3}\\n','eval [list set z $c]\\n','catch {set z 3}\\n','catch $::cfg\\n','foreach q {1 2} $::cfg\\n','if 1 $::cfg\\n','subst {[set z 4]}\\n','lsort -command {string compare} {b a}\\n','after 0 {set zz 1}\\n','eval {eval {set z 4}}\\n'])
    q=s.replace('$c','1')
    o=[f'eval {{if {{{c}}} {{return [{s}]}}}}\\n',f'time {{if {{{c}}} {{return [{s}]}}}}\\n',f'if {{{c}}} {{eval {{return [{s}]}}}}\\n',f'if {{{c}}} {{eval return [list [{s}]]}}\\n',f'set s {{return [{s}]}}\\nif {{{c}}} $s\\n',f'set s {{return [{s}]}}\\nif {{{c}}} {{eval $s}}\\n',f'set s {{return [{s}]}}\\nif {{{c}}} {{time $s}}\\n',f'if {{{c}}} {{foreach q {{1}} {{eval {{return [{s}]}}}}}}\\n']
    if s!='self' and 'my ' not in s:o+=[f'set s {{return [{q}]}}\\nif {{{c}}} {{uplevel 1 $s}}\\n',f'if {{{c}}} {{uplevel 1 {{return [{q}]}}}}\\n',f'if {{{c}}} {{namespace eval :: {{return -code return [{q}]}}}}\\n']
    return R.choice(o)
ind=lambda s:'""",1).replace("    pre=''\n","    pre=early(e) if EV and R.random()<.6 else ''\n",1).replace("o=['set cnt 0']","o=['set cnt 0'+(R.choice(['; set cfg {set z 5}','; set cfg {}']) if EV else '')]")
open('gen.py','w').write(s)
