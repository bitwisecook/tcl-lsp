# list the rewrite codes head and base make for each case
import re,sys
from run import opt,NEW,BASE,sh
r=sys.argv[1]
for f in sys.argv[2:]:
  for b in re.split(r'(?m)^### ',open(f).read())[1:]:
    n,s=b.split('\n',1)
    c=lambda x:' '.join(re.findall(r'(?m)^# (O\d+)',x))
    on,ob=opt(NEW,r,s),opt(BASE,r,s)
    A,B,C=sh(r,s),sh(r,on),sh(r,ob)
    print(f'{n:28} new[{c(on)}] base[{c(ob)}] new_ok={A==B} base_ok={A==C}'+('  <<' if c(on)!=c(ob) else ''))
