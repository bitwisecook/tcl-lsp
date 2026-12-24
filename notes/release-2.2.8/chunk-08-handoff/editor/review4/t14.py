from drv import *; from t9 import ren
import collections,time,os
H={'here.tcl':'proc helper {} {}\nhelper\n','p.tcl':'helper\n'}
def go(b,txt,delay):
    r=ren(b,H,'here.tcl','helper',delay=delay,edits={'here.tcl':txt});return r.get('code','ok') if r else None
print(os.getloadavg())
for d in (.3,1,1.5,3):
    print('delay',d,'new dialect',collections.Counter(go('./srvA','# tcl-dialect: tcl8.4\nproc helper {} {}\nhelper\n',d) for _ in range(10)),'new control',collections.Counter(go('./srvA','# plain comment x\nproc helper {} {}\nhelper\n',d) for _ in range(6)),flush=True)
print('old',collections.Counter(go('../srv-rust','# tcl-dialect: tcl8.4\nproc helper {} {}\nhelper\n',1) for _ in range(10)))
